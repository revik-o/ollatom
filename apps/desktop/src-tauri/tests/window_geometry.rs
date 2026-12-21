#[path = "../src/api/application_startup/window_geometry.rs"]
#[allow(dead_code)]
mod window_geometry;

use tauri::{PhysicalPosition, PhysicalSize};
use window_geometry::initial_geometry;

#[test]
fn sizes_and_centers_on_a_full_hd_monitor() {
    let (size, position) = initial_geometry(
        PhysicalSize::new(1920, 1080),
        PhysicalPosition::new(0, 0),
        PhysicalSize::new(0, 0),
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
    );

    assert_eq!(size, PhysicalSize::new(1904, 1160));
    assert_eq!(position, PhysicalPosition::new(-2400, 420));
}
