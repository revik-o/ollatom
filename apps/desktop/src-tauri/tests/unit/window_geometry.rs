use crate::api::application_startup::window_geometry::initial_geometry;
use tauri::{PhysicalPosition, PhysicalSize};

#[test]
fn sizes_and_centers_on_a_full_hd_monitor() {
    let (size, position) = initial_geometry(
        PhysicalSize::new(1920, 1080),
        PhysicalPosition::new(0, 0),
        PhysicalSize::new(0, 0),
        1.0,
    );

    assert_eq!(size, PhysicalSize::new(1280, 720));
    assert_eq!(position, PhysicalPosition::new(320, 180));
}

#[test]
fn accounts_for_native_decorations_and_the_monitor_origin() {
    let (size, position) = initial_geometry(
        PhysicalSize::new(2880, 1800),
        PhysicalPosition::new(-2880, 120),
        PhysicalSize::new(16, 40),
        1.0,
    );

    assert_eq!(size, PhysicalSize::new(1904, 1160));
    assert_eq!(position, PhysicalPosition::new(-2400, 420));
}

#[test]
fn rounds_odd_work_area_offsets_on_negative_monitors() {
    let (size, position) = initial_geometry(
        PhysicalSize::new(1923, 1083),
        PhysicalPosition::new(-1923, -1083),
        PhysicalSize::new(0, 0),
        1.0,
    );
    assert_eq!(size, PhysicalSize::new(1282, 722));
    assert_eq!(position, PhysicalPosition::new(-1603, -903));
}

#[test]
fn centers_the_minimum_window_size_on_a_scaled_display() {
    let (size, position) = initial_geometry(
        PhysicalSize::new(1600, 1000),
        PhysicalPosition::new(0, 0),
        PhysicalSize::new(16, 40),
        1.5,
    );

    assert_eq!(size, PhysicalSize::new(1200, 900));
    assert_eq!(position, PhysicalPosition::new(192, 30));
}
