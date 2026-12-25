use crate::api::gtk_window_controls::{GtkWindowControls, parse_gtk_window_controls};

#[test]
fn gtk_layout_defaults_to_right_with_standard_order() {
    assert_eq!(
        parse_gtk_window_controls(None),
        GtkWindowControls {
            names: vec!["minimize".into(), "maximize".into(), "close".into()],
            left_count: 0,
        }
    );
}

#[test]
fn gtk_layout_preserves_declared_control_order() {
    assert_eq!(
        parse_gtk_window_controls(Some("close,maximize,minimize:menu")),
        GtkWindowControls {
            names: vec!["close".into(), "maximize".into(), "minimize".into()],
            left_count: 3,
        }
    );
}

#[test]
fn split_layout_preserves_both_sides_and_deduplicates_buttons() {
    let layout = parse_gtk_window_controls(Some("menu,close,close:minimize,maximize,close"));
    assert_eq!(layout.left_count, 1);
    assert_eq!(layout.names, ["close", "minimize", "maximize"]);
}
