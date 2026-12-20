use std::{
    io,
    path::{Path, PathBuf},
};
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub(crate) struct StageLogger {
    file: tokio::fs::File,
    output: tokio::io::Stdout,
    stdout_available: bool,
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
    pub(crate) async fn open(path: PathBuf) -> io::Result<Self> {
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
        })
    }

    pub(crate) async fn write(&mut self, value: &impl serde::Serialize) -> io::Result<()> {
        let mut line = serde_json::to_vec(value).map_err(io::Error::other)?;
        line.push(b'\n');
        write_line(&mut self.file, &line).await?;

        if self.stdout_available {
            match write_line(&mut self.output, &line).await {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::BrokenPipe => self.stdout_available = false,
                Err(error) => return Err(error),
            }
        }

        Ok(())
    }
}

async fn write_line(writer: &mut (impl AsyncWrite + Unpin), line: &[u8]) -> io::Result<()> {
    writer.write_all(line).await?;
    writer.flush().await
}

#[cfg(test)]
#[path = "../tests/unit/logging.rs"]
mod tests;
