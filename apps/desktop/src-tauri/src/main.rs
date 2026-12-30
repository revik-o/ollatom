#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use app_lib::run;
#[cfg(target_os = "linux")]
use gtk::glib;
#[cfg(target_os = "linux")]
use std::env;

fn main() {
    #[cfg(target_os = "linux")]
    configure_linux_backend();
    run();
}

#[cfg(target_os = "linux")]
fn is_linux_x11_backend() -> bool {
    env::var_os("OLLATOM_FORCE_X11").is_some()
}

#[cfg(target_os = "linux")]
fn is_linux_wayland_backend() -> bool {
    env::var_os("WAYLAND_DISPLAY").is_some() && env::var_os("GDK_BACKEND").is_none()
}

#[cfg(target_os = "linux")]
fn configure_linux_backend() {
    if is_linux_x11_backend() {
        glib::setenv("GDK_BACKEND", "x11", true).expect("GDK_BACKEND should be configurable before application startup");
    } else if is_linux_wayland_backend() {
        glib::setenv("GDK_BACKEND", "wayland,x11", false)
            .expect("GDK_BACKEND should be configurable before application startup");
    }
}
