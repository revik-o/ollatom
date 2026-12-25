#[cfg(target_os = "linux")]
use crate::api::gtk_window_controls::{GtkWindowControls, parse_gtk_window_controls};
use application::AppContext;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tokio::sync::watch;

#[cfg(target_os = "linux")]
mod gtk;
mod state;
mod window_appearance;
pub(crate) mod window_geometry;
#[cfg(target_os = "linux")]
use gtk::install_gtk_layout_listener;
use window_appearance::{apply_backdrop, initial_chrome_metrics};
use window_geometry::configure_initial_window_geometry;

const WINDOW_APPEARANCE_CHANGED_EVENT: &str = "window-appearance-changed";
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WindowTheme {
    Black,
    White,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BackdropKind {
    #[cfg(windows)]
    Acrylic,
    #[cfg(all(target_os = "macos", feature = "macos-direct"))]
    Vibrancy,
    #[cfg(all(target_os = "linux", feature = "wayland-blur"))]
    WaylandBlur,
    Opaque,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowChromeMode {
    #[cfg(target_os = "linux")]
    ClientDrawn,
    #[cfg(not(target_os = "linux"))]
    NativeStandard,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowControlsSide {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Left,
    #[cfg(any(target_os = "linux", windows))]
    Right,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowChromeMetrics {
    pub mode: WindowChromeMode,
    pub controls: Vec<String>,
    pub title_bar_height: f64,
    pub controls_side: WindowControlsSide,
    pub left_control_count: usize,
    pub controls_inset_start: f64,
    pub controls_inset_end: f64,
    pub scale_factor: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupSnapshot {
    pub is_debug_build: bool,
    pub backdrop: BackdropKind,
    pub chrome: WindowChromeMetrics,
}

type StartupResources = Result<Arc<AppContext>, String>;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub struct StartupState {
    resources: watch::Sender<Option<StartupResources>>,
    snapshot: Mutex<StartupSnapshot>,
}

pub(crate) fn initialize(application: &mut tauri::App) -> Result<(), Box<dyn Error>> {
    let window = application
        .get_webview_window("main")
        .ok_or("the main window is missing from the Tauri configuration")?;

    let theme = if matches!(window.theme(), Ok(tauri::Theme::Dark)) {
        WindowTheme::Black
    } else {
        WindowTheme::White
    };

    application.manage(StartupState::new(StartupSnapshot {
        is_debug_build: cfg!(debug_assertions),
        backdrop: apply_backdrop(&window, theme),
        chrome: initial_chrome_metrics(&window),
    }));

    #[cfg(target_os = "linux")]
    install_gtk_layout_listener(&window, application.handle().clone());

    application.manage(application::WorkspaceSearch::default());
    
    let configuration_directory = application.path().app_config_dir()?;
    let data_directory = application.path().app_local_data_dir()?;

    if let Err(error) = configure_initial_window_geometry(&window) {
        log::warn!("Could not configure the initial window geometry: {error}");
    }

    window.show()?;

    let handle = application.handle().clone();

    tauri::async_runtime::spawn(async move {
        let result = AppContext::initialize(&configuration_directory, &data_directory).await;

        if let Err(error) = &result {
            log::error!("Background initialization failed: {error}");
        }
        
        handle.state::<StartupState>().complete_resources(result);
    });

    Ok(())
}

#[tauri::command]
pub(crate) async fn wait_for_background_ready(startup: State<'_, StartupState>) -> Result<StartupSnapshot, String> {
    startup.resources().await?;
    startup.snapshot()
}

#[tauri::command]
pub(crate) fn set_window_appearance(
    app: AppHandle,
    startup: State<'_, StartupState>,
    theme: WindowTheme,
) -> Result<BackdropKind, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "the main window is unavailable".to_owned())?;

    let backdrop = apply_backdrop(&window, theme);
    let snapshot = startup.update_backdrop(backdrop.clone())?;
    let _ = app.emit(WINDOW_APPEARANCE_CHANGED_EVENT, snapshot);

    Ok(backdrop)
}

#[tauri::command]
pub(crate) fn set_window_interactive_regions(regions: Vec<LogicalRect>) -> Result<(), String> {
    let are_regions_valid = regions.iter().all(is_valid_interactive_region);

    if !are_regions_valid {
        return Err("interactive regions must be finite, non-negative rectangles".to_owned());
    }

    Ok(())
}

pub(crate) fn is_valid_interactive_region(region: &LogicalRect) -> bool {
    let has_finite_origin = region.x.is_finite() && region.y.is_finite();
    let has_finite_size = region.width.is_finite() && region.height.is_finite();
    let has_non_negative_size = region.width >= 0.0 && region.height >= 0.0;

    has_finite_origin && has_finite_size && has_non_negative_size
}
