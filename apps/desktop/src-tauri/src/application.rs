use crate::api::{application_configuration, application_file_search, application_llm, application_startup};
use log::LevelFilter;
#[cfg(mobile)]
use tauri::mobile_entry_point;
use tauri::{Builder, Manager, generate_context, generate_handler};
use tauri_plugin_log::Builder as LogBuilder;
#[cfg(desktop)]
use tauri_plugin_single_instance::init as init_single_instance;

#[cfg_attr(mobile, mobile_entry_point)]
pub fn run() {
    let application_builder = Builder::default();

    #[cfg(desktop)]
    let application_builder = application_builder.plugin(init_single_instance(
        |application, _arguments, _current_working_directory| {
            if let Some(main_window) = application.get_webview_window("main") {
                let _show_result = main_window.show();
                let _unminimize_result = main_window.unminimize();
                let _focus_result = main_window.set_focus();
            }
        },
    ));

    application_builder
        .setup(|app| {
            application_startup::initialize(app)?;

            if cfg!(debug_assertions) {
                app.handle()
                    .plugin(LogBuilder::default().level(LevelFilter::Info).build())?;
            }

            Ok(())
        })
        .invoke_handler(generate_handler![
            application_configuration::get_application_config_value_by_key,
            application_configuration::set_application_config_value,
            application_file_search::search_workspace_files,
            application_llm::list_local_models,
            application_llm::get_model_reasoning_capabilities,
            application_startup::wait_for_background_ready,
            application_startup::set_window_appearance,
            application_startup::set_window_interactive_regions
        ])
        .run(generate_context!())
        .expect("error while running tauri application");
}
