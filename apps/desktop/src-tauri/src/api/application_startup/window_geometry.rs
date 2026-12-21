use tauri::{PhysicalPosition, PhysicalSize, WebviewWindow};

pub(super) fn configure_initial_window_geometry(window: &WebviewWindow) -> tauri::Result<()> {
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| window.available_monitors().ok()?.into_iter().next());

    let Some(monitor) = monitor else {
        return window.center();
    };

    let inner_size = window.inner_size()?;
    let outer_size = window.outer_size()?;
    let frame_size = PhysicalSize::new(
        outer_size.width.saturating_sub(inner_size.width),
        outer_size.height.saturating_sub(inner_size.height),
    );

    let (size, position) = initial_geometry(*monitor.size(), *monitor.position(), frame_size);
    window.set_size(size)?;
    window.set_position(position)?;

    Ok(())
}

pub(super) fn initial_geometry(
    monitor_size: PhysicalSize<u32>,
    monitor_position: PhysicalPosition<i32>,
    frame_size: PhysicalSize<u32>,
) -> (PhysicalSize<u32>, PhysicalPosition<i32>) {
    let outer_size = PhysicalSize::new(
        f64::from(monitor_size.width) / 1.5,
        f64::from(monitor_size.height) / 1.5,
    )
    .cast::<u32>();

    let inner_size = PhysicalSize::new(
        outer_size.width.saturating_sub(frame_size.width).max(1),
        outer_size.height.saturating_sub(frame_size.height).max(1),
    );

    // Calculate the position from the requested size because resizing may be asynchronous.
    let position = PhysicalPosition::new(
        f64::from(monitor_position.x) + f64::from(monitor_size.width.saturating_sub(outer_size.width)) / 2.0,
        f64::from(monitor_position.y) + f64::from(monitor_size.height.saturating_sub(outer_size.height)) / 2.0,
    )
    .cast::<i32>();

    (inner_size, position)
}
