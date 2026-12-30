use super::{LocalInspection, LocalInspectionOptions, LocalInspectionResult};
use crate::{SandboxNetworkPolicy, SandboxedCommandOptions, execute_command_in_directory_with_arguments_and_options};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::from_str;
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::tempdir;
use tokio::time::timeout;
use url::Url;

const BROWSER_INSPECTION_TIMEOUT: Duration = Duration::from_secs(15);
const MAXIMUM_SCREENSHOT_BYTES: usize = 150 * 1024;
const BROWSER_HELPER: &str = include_str!("browser.cjs");

#[derive(Deserialize)]
struct BrowserInspectionResponse {
    inspection: LocalInspection,
    screenshot: Option<String>,
}

pub(super) async fn inspect_with_browser(
    local_url: &Url,
    inspection_options: &LocalInspectionOptions,
) -> Result<LocalInspectionResult, String> {
    let node_executable = configured_path("OLLATOM_INSPECTION_NODE", &["/usr/bin/node", "/usr/local/bin/node"])
        .ok_or("Node executable unavailable")?;
    let playwright_directory = configured_path(
        "OLLATOM_INSPECTION_PLAYWRIGHT",
        &[
            "/usr/local/lib/node_modules/playwright",
            "/usr/lib/node_modules/playwright",
        ],
    )
    .ok_or("Playwright package unavailable")?;
    let chromium_executable = configured_path(
        "OLLATOM_INSPECTION_CHROMIUM",
        &[
            "/usr/bin/chromium",
            "/usr/bin/google-chrome",
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        ],
    )
    .ok_or("Chromium executable unavailable")?;
    let node_directory = node_executable
        .parent()
        .ok_or("Node executable directory unavailable")?;
    let chromium_directory = chromium_executable
        .parent()
        .ok_or("Chromium executable directory unavailable")?;
    let playwright_modules_directory = playwright_directory
        .parent()
        .ok_or("Playwright package directory unavailable")?;
    let temporary_workspace = tempdir().map_err(|error| error.to_string())?;
    let command_options = SandboxedCommandOptions::new()
        .network_policy(SandboxNetworkPolicy::Allowed)
        .executable_search_directory(node_directory)
        .additional_read_only_directory(node_directory)
        .additional_read_only_directory(playwright_modules_directory)
        .additional_read_only_directory(chromium_directory);
    let helper_arguments = [
        "-e".to_owned(),
        BROWSER_HELPER.to_owned(),
        "--".to_owned(),
        playwright_directory
            .to_str()
            .ok_or("Playwright package path must be UTF-8")?
            .to_owned(),
        chromium_executable
            .to_str()
            .ok_or("Chromium executable path must be UTF-8")?
            .to_owned(),
        local_url.to_string(),
        inspection_options.wait_milliseconds.to_string(),
        inspection_options.capture_screenshot.to_string(),
        inspection_options.click_text.clone().unwrap_or_default(),
    ];
    let mut command_handle = execute_command_in_directory_with_arguments_and_options(
        temporary_workspace.path(),
        node_executable,
        helper_arguments,
        command_options,
    )
    .map_err(|error| error.to_string())?;
    let command_outcome = match timeout(BROWSER_INSPECTION_TIMEOUT, &mut command_handle).await {
        Ok(Ok(command_outcome)) if command_outcome.succeeded() => command_outcome,
        Ok(Ok(command_outcome)) => {
            let error_excerpt = command_outcome
                .terminal_logs
                .standard_error
                .chars()
                .take(512)
                .collect::<String>();
            return Err(format!(
                "browser process did not complete successfully: {error_excerpt}"
            ));
        }
        Ok(Err(command_error)) => return Err(command_error.to_string()),
        Err(_) => {
            let _ = command_handle.terminate_and_wait().await;
            return Err("browser inspection exceeded its 15-second timeout".into());
        }
    };
    let browser_response: BrowserInspectionResponse = from_str(&command_outcome.terminal_logs.standard_output)
        .map_err(|error| format!("invalid browser inspection response: {error}"))?;
    let screenshot = browser_response
        .screenshot
        .and_then(|encoded_screenshot| STANDARD.decode(encoded_screenshot).ok())
        .filter(|screenshot| screenshot.len() <= MAXIMUM_SCREENSHOT_BYTES && inspection_options.capture_screenshot);
    let mut inspection = browser_response.inspection;
    inspection.mode = if screenshot.is_some() { "visual" } else { "dom_text" }.into();
    Ok(LocalInspectionResult { inspection, screenshot })
}

fn configured_path(environment_variable: &str, default_paths: &[&str]) -> Option<PathBuf> {
    if let Some(configured_path) = env::var_os(environment_variable) {
        let configured_path = PathBuf::from(configured_path);
        return configured_path
            .is_absolute()
            .then(|| fs::canonicalize(configured_path).ok())
            .flatten();
    }
    default_paths
        .iter()
        .find_map(|default_path| fs::canonicalize(Path::new(default_path)).ok())
}
