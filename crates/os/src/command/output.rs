use super::*;

pub(super) fn spawn_output_reader<OutputStream>(
    mut output_stream: OutputStream,
    destination: OutputDestination,
    output_sender: mpsc::Sender<OutputMessage>,
) -> JoinHandle<()>
where
    OutputStream: AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut output_buffer = [0_u8; OUTPUT_BUFFER_BYTE_COUNT + 3];
        let mut remaining_bytes = 0;

        loop {
            match output_stream.read(&mut output_buffer[remaining_bytes..]).await {
                Ok(0) => {
                    if remaining_bytes > 0 {
                        let _ = output_sender
                            .send(OutputMessage::Chunk {
                                destination,
                                bytes: output_buffer[..remaining_bytes].to_vec(),
                            })
                            .await;
                    }

                    let _ = output_sender.send(OutputMessage::Closed).await;
                    
                    return;
                }
                Ok(bytes_read) => {
                    let available = remaining_bytes.saturating_add(bytes_read);
                    let complete = complete_utf8_prefix_length(&output_buffer[..available]);

                    if complete > 0
                        && output_sender
                            .send(OutputMessage::Chunk {
                                destination,
                                bytes: output_buffer[..complete].to_vec(),
                            })
                            .await
                            .is_err()
                    {
                        return;
                    }

                    output_buffer.copy_within(complete..available, 0);
                    remaining_bytes = available.saturating_sub(complete);
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => {
                    let _ = output_sender.send(OutputMessage::Failed(error.to_string())).await;
                    return;
                }
            }
        }
    })
}

fn complete_utf8_prefix_length(bytes: &[u8]) -> usize {
    let mut offset = 0;

    while let Err(error) = std::str::from_utf8(&bytes[offset..]) {
        offset = offset.saturating_add(error.valid_up_to());
        
        match error.error_len() {
            Some(invalid_bytes) => offset = offset.saturating_add(invalid_bytes),
            None => return offset,
        }
    }
    
    bytes.len()
}

pub(super) async fn join_output_reader(output_reader: JoinHandle<()>) -> Result<(), CommandError> {
    match output_reader.await {
        Ok(()) => Ok(()),
        Err(error) if error.is_cancelled() => Ok(()),
        Err(error) => Err(CommandError::Output(error.to_string())),
    }
}

pub(super) fn append_output(
    terminal_logs: &Arc<Mutex<TerminalLogs>>,
    destination: OutputDestination,
    bytes: &[u8],
) -> Result<(), CommandError> {
    let decoded_output = String::from_utf8_lossy(bytes);
    let mut terminal_logs = terminal_logs
        .lock()
        .map_err(|_| CommandError::Output("terminal log lock was poisoned".into()))?;

    match destination {
        OutputDestination::StandardOutput => {
            terminal_logs.standard_output.push_str(&decoded_output);
        }
        OutputDestination::StandardError => {
            terminal_logs.standard_error.push_str(&decoded_output);
        }
    }
    terminal_logs.combined_output.push_str(&decoded_output);

    Ok(())
}

pub(super) fn command_semaphore() -> &'static Arc<Semaphore> {
    static COMMAND_SEMAPHORE: OnceLock<Arc<Semaphore>> = OnceLock::new();

    COMMAND_SEMAPHORE.get_or_init(|| Arc::new(Semaphore::new(MAXIMUM_CONCURRENT_COMMAND_COUNT)))
}

pub(super) fn output_drain_deadline() -> Result<tokio::time::Instant, CommandError> {
    tokio::time::Instant::now()
        .checked_add(OUTPUT_DRAIN_TIMEOUT)
        .ok_or_else(|| CommandError::Output("output drain deadline overflowed".into()))
}
