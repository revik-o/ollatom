use crate::api::application_startup::StartupState;
use application::ApplicationConfigurationUpdateStatus;
use serde_json::Value;
use tauri::State;

#[tauri::command]
pub async fn get_application_config_value_by_key(
    startup: State<'_, StartupState>,
    key: String,
) -> Result<Value, String> {
    startup.resources().await?.configuration.get(&key).await
}

#[tauri::command]
pub async fn set_application_config_value(
    startup: State<'_, StartupState>,
    key: String,
    value: Value,
) -> Result<ApplicationConfigurationUpdateStatus, String> {
    startup.resources().await?.configuration.set(key, value).await
}
