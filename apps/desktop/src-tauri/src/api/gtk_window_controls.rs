#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct GtkWindowControls {
    pub(crate) names: Vec<String>,
    pub(crate) left_count: usize,
}

pub(crate) fn parse_gtk_window_controls(layout: Option<&str>) -> GtkWindowControls {
    let mut names = Vec::new();
    let mut left_count = 0;

    if let Some((left, right)) = layout.and_then(|layout| layout.split_once(':')) {
        for (index, side) in [left, right].into_iter().enumerate() {
            for name in side.split(',').map(str::trim) {
                if matches!(name, "minimize" | "maximize" | "close") && !names.iter().any(|existing| existing == name) {
                    names.push(name.to_owned());
                }
            }
            
            if index == 0 {
                left_count = names.len();
            }
        }
    }

    if names.is_empty() {
        names = vec!["minimize".into(), "maximize".into(), "close".into()];
    }
    
    GtkWindowControls { names, left_count }
}
