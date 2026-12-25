use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let application_builder = tauri::Builder::default();

    #[cfg(desktop)]
    let application_builder = application_builder.plugin(tauri_plugin_single_instance::init(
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
            crate::api::application_startup::initialize(app)?;

            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            crate::api::application_configuration::get_application_config_value_by_key,
            crate::api::application_configuration::set_application_config_value,
            crate::api::application_file_search::search_workspace_files,
            crate::api::application_llm::list_local_models,
            crate::api::application_llm::get_model_reasoning_capabilities,
            crate::api::application_startup::wait_for_background_ready,
            crate::api::application_startup::set_window_appearance,
            crate::api::application_startup::set_window_interactive_regions
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
