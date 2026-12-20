use crate::command::{OutputDestination, TerminalOutputBuffer};

#[test]
fn snapshots_preserve_interleaved_output_across_blocks() {
    let mut buffer = TerminalOutputBuffer::default();
    let text = "é".repeat(32_000);
    buffer.append(OutputDestination::StandardOutput, &text).unwrap();
    buffer.append(OutputDestination::StandardError, "error").unwrap();
    let initial = buffer.clone();
    buffer.append(OutputDestination::StandardOutput, "out").unwrap();
    buffer.append(OutputDestination::StandardError, &text).unwrap();
    let logs = buffer.snapshot();
    assert_eq!(logs.standard_output, format!("{text}out"));
    assert_eq!(logs.standard_error, format!("error{text}"));
    assert_eq!(logs.combined_output, format!("{text}errorout{text}"));
    assert_eq!(initial.snapshot().combined_output, format!("{text}error"));
}
