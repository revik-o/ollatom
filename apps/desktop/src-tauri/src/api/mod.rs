pub(crate) mod application_configuration;
pub(crate) mod application_infrastructure;
pub(crate) mod application_llm;
pub(crate) mod application_startup;

#[cfg(target_os = "linux")]
mod gtk_window_controls;
