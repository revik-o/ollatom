use crate::basic_tools::command_tool::bounded_output;

#[test]
fn command_output_truncation_preserves_utf8_head_and_tail() {
    let output = "αβγδεζηθ";
    assert_eq!(bounded_output(output, output.len()), (output.into(), 0));
    let (truncated, omitted) = bounded_output(output, 8);
    assert_eq!(omitted, 8);
    assert_eq!(truncated, "αβ\n[... 8 bytes omitted ...]\nηθ");
}
