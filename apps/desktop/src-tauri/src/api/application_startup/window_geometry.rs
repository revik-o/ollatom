use tauri::{LogicalSize, PhysicalPosition, PhysicalSize, Result, WebviewWindow};

const MIN_WINDOW_SIZE: LogicalSize<u32> = LogicalSize::new(800, 600);

pub(super) fn configure_initial_window_geometry(window: &WebviewWindow) -> Result<()> {
    window.set_min_size(Some(MIN_WINDOW_SIZE))?;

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

    let (size, position) = initial_geometry(
        monitor.work_area().size,
        monitor.work_area().position,
        frame_size,
        monitor.scale_factor(),
    );

    window.set_size(size)?;
    window.set_position(position)?;

    Ok(())
}

pub(crate) fn initial_geometry(
    monitor_size: PhysicalSize<u32>,
    monitor_position: PhysicalPosition<i32>,
    frame_size: PhysicalSize<u32>,
    scale_factor: f64,
) -> (PhysicalSize<u32>, PhysicalPosition<i32>) {
    let scaled = |extent: u32| extent.saturating_sub(extent.saturating_add(1) / 3);
    let minimum = MIN_WINDOW_SIZE.to_physical::<u32>(scale_factor);
    let inner_size = PhysicalSize::new(
        scaled(monitor_size.width)
            .saturating_sub(frame_size.width)
            .max(minimum.width),
        scaled(monitor_size.height)
            .saturating_sub(frame_size.height)
            .max(minimum.height),
    );
    let outer_size = PhysicalSize::new(
        inner_size.width.saturating_add(frame_size.width),
        inner_size.height.saturating_add(frame_size.height),
    );

    let center = |origin: i32, extent: u32, size: u32| {
        let spare = extent.saturating_sub(size);
        let lower = origin.saturating_add_unsigned(spare / 2);

        if lower >= 0 && !spare.is_multiple_of(2) {
            lower.saturating_add(1)
        } else {
            lower
        }
    };

    let position = PhysicalPosition::new(
        center(monitor_position.x, monitor_size.width, outer_size.width),
        center(monitor_position.y, monitor_size.height, outer_size.height),
    );

    (inner_size, position)
}
