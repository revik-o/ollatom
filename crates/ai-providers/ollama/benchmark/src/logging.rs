use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncWrite, AsyncWriteExt};

#[derive(Clone, Copy, Eq, PartialEq)]
enum ConsoleStreamSection {
    Thinking,
    Assistant,
}

pub(crate) struct StageLogger {
    file: tokio::fs::File,
    output: tokio::io::Stdout,
    stdout_available: bool,
    json_stdout: bool,
    active_stream_section: Option<ConsoleStreamSection>,
    screenshot_directory: PathBuf,
    stage_name: String,
    current_round: u16,
    screenshot_artifacts: BTreeMap<(String, usize), serde_json::Value>,
}

pub(crate) async fn resolve_log_path(path: &Path, workspace: &Path) -> io::Result<PathBuf> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));

    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("log must have a file name"))?;
        
    let parent = tokio::fs::canonicalize(parent).await?;

    if parent.starts_with(workspace) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the stage log must be outside the writable workspace",
        ));
    }

    Ok(parent.join(name))
}

impl StageLogger {
    pub(crate) async fn open(path: PathBuf, json_stdout: bool) -> io::Result<Self> {
        let screenshot_directory = path
            .parent()
            .ok_or_else(|| io::Error::other("stage log parent is missing"))?
            .join("screenshots");
        let stage_name = path
            .file_stem()
            .and_then(std::ffi::OsStr::to_str)
            .ok_or_else(|| io::Error::other("stage log name must be UTF-8"))?
            .to_owned();
        let file = tokio::task::spawn_blocking(move || {
            let file = filesystem::open_or_create_owner_only_file(&path)?;
            file.set_len(0)?;
            Ok::<_, io::Error>(file)
        })
        .await
        .map_err(io::Error::other)??;

        Ok(Self {
            file: tokio::fs::File::from_std(file),
            output: tokio::io::stdout(),
            stdout_available: true,
            json_stdout,
            active_stream_section: None,
            screenshot_directory,
            stage_name,
            current_round: 0,
            screenshot_artifacts: BTreeMap::new(),
        })
    }

    pub(crate) async fn write(&mut self, value: &impl serde::Serialize) -> io::Result<()> {
        let mut serialized_value = serde_json::to_value(value).map_err(io::Error::other)?;

        if serialized_value["kind"] == "event" && serialized_value["data"]["event"]["type"] == "provider_round_started" {
            self.current_round = serialized_value["data"]["event"]["data"]["round"]
                .as_u64()
                .and_then(|round| u16::try_from(round).ok())
                .unwrap_or(self.current_round);
        }

        if serialized_value["kind"] == "event"
            && serialized_value["data"]["event"]["type"] == "tool"
            && serialized_value["data"]["event"]["data"]["state"] == "finished"
        {
            self.externalize_tool_attachments(&mut serialized_value["data"]["event"]["data"]["output"])
                .await?;
        } else if serialized_value["kind"] == "outcome" {
            let run_response = serialized_value.pointer_mut("/result/Ok/response");

            if let Some(run_response) = run_response {
                let response = if run_response.get("partial_response").is_some() {
                    &mut run_response["partial_response"]
                } else {
                    run_response
                };

                if let Some(tool_executions) = response
                    .get_mut("tool_executions")
                    .and_then(serde_json::Value::as_array_mut)
                {
                    for tool_execution in tool_executions {
                        self.externalize_tool_attachments(&mut tool_execution["output"]).await?;
                    }
                }
            }
        }

        let mut line = serde_json::to_vec(&serialized_value).map_err(io::Error::other)?;
        
        line.push(b'\n');
        write_line(&mut self.file, &line).await?;

        if self.stdout_available {
            self.write_console(&serialized_value, &line).await?;
        }

        Ok(())
    }

    async fn write_console(&mut self, serialized_value: &serde_json::Value, raw_json_line: &[u8]) -> io::Result<()> {
        if self.json_stdout {
            return self.write_stdout_bytes(raw_json_line).await;
        }

        if let Some((section, delta_text)) = extract_console_stream_delta(serialized_value) {
            if self.active_stream_section != Some(section) {
                if self.active_stream_section.is_some() {
                    self.write_stdout_bytes(b"\x1b[0m\n").await?;
                }
                
                let section_header: &[u8] = match section {
                    ConsoleStreamSection::Thinking => b"\n\x1b[2m[thinking]\n",
                    ConsoleStreamSection::Assistant => b"\n\x1b[1;36m[assistant]\x1b[0m\n",
                };
                
                self.write_stdout_bytes(section_header).await?;
                self.active_stream_section = Some(section);
            }

            return self.write_stdout_bytes(delta_text.as_bytes()).await;
        }

        if self.active_stream_section.take().is_some() {
            self.write_stdout_bytes(b"\x1b[0m\n").await?;
        }

        self.write_stdout_bytes(raw_json_line).await
    }

    async fn write_stdout_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        match write_line(&mut self.output, bytes).await {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
                self.stdout_available = false;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
    async fn externalize_tool_attachments(&mut self, tool_output: &mut serde_json::Value) -> io::Result<()> {
        let Some(call_identifier) = tool_output["call_id"].as_str().map(str::to_owned) else {
            return Ok(());
        };

        let Some(attachments) = tool_output
            .get_mut("attachments")
            .and_then(serde_json::Value::as_array_mut)
        else {
            return Ok(());
        };

        for (attachment_index, attachment) in attachments.iter_mut().enumerate() {
            let artifact_key = (call_identifier.clone(), attachment_index);

            let metadata = if let Some(existing_metadata) = self.screenshot_artifacts.get(&artifact_key) {
                existing_metadata.clone()
            } else {
                let attachment_data: llm::ToolAttachment =
                    serde_json::from_value(std::mem::take(attachment)).map_err(io::Error::other)?;
                let metadata = self.persist_attachment(&attachment_data).await?;
                self.screenshot_artifacts.insert(artifact_key, metadata.clone());
                metadata
            };

            *attachment = metadata;
        }

        Ok(())
    }

    async fn persist_attachment(&self, attachment: &llm::ToolAttachment) -> io::Result<serde_json::Value> {
        match tokio::fs::create_dir(&self.screenshot_directory).await {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }

        if tokio::fs::canonicalize(&self.screenshot_directory).await? != self.screenshot_directory {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "screenshot directory must not be a symbolic link",
            ));
        }
        
        let extension = match attachment.media_type.as_str() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => "bin",
        };

        let artifact_filename = format!(
            "{}-round-{}-{}.{}",
            self.stage_name,
            self.current_round,
            self.screenshot_artifacts.len().saturating_add(1),
            extension
        );

        let artifact_path = self.screenshot_directory.join(artifact_filename);
        let file_path = artifact_path.clone();
        let data = attachment.data.clone();

        tokio::task::spawn_blocking(move || {
            use std::io::Write;
            let mut file = filesystem::open_or_create_owner_only_file(&file_path)?;
            file.set_len(0)?;
            file.write_all(&data)
        })
        .await
        .map_err(io::Error::other)??;

        Ok(serde_json::json!({
            "path": artifact_path,
            "media_type": attachment.media_type,
            "bytes": attachment.data.len(),
        }))
    }
}

fn extract_console_stream_delta(serialized_value: &serde_json::Value) -> Option<(ConsoleStreamSection, &str)> {
    let kind = serialized_value.get("kind")?.as_str()?;
    
    if !matches!(kind, "event" | "coalesced_delta") {
        return None;
    }

    let event = serialized_value.get("data")?.get("event")?;
    let event_type = event.get("type")?.as_str()?;
    let delta_text = event.get("data")?.as_str()?;

    match event_type {
        "reasoning_summary_delta" => Some((ConsoleStreamSection::Thinking, delta_text)),
        "response_delta" => Some((ConsoleStreamSection::Assistant, delta_text)),
        _ => None,
    }
}

async fn write_line(writer: &mut (impl AsyncWrite + Unpin), line: &[u8]) -> io::Result<()> {
    writer.write_all(line).await?;
    writer.flush().await
}
