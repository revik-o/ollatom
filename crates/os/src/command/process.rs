use super::*;
#[cfg(unix)]
use nix::{
    errno::Errno,
    sys::signal::{Signal, killpg},
    unistd::Pid,
};
#[cfg(windows)]
use std::env;
#[cfg(unix)]
use std::io::ErrorKind;

#[cfg(unix)]
pub(super) fn configure_process_group(process_command: &mut Command) {
    process_command.process_group(0);
}

#[cfg(all(not(unix), not(windows)))]
pub(super) fn configure_process_group(_process_command: &mut Command) {}

#[cfg(unix)]
pub(super) async fn terminate_process_tree(
    process_identifier: Option<u32>,
    child_process: &mut Child,
) -> Result<(), CommandError> {
    terminate_remaining_descendants(process_identifier)?;

    match child_process.start_kill() {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::InvalidInput => Ok(()),
        Err(error) => Err(CommandError::Termination(error.to_string())),
    }
}

#[cfg(unix)]
pub(super) fn terminate_remaining_descendants(process_identifier: Option<u32>) -> Result<(), CommandError> {
    signal_process_group(process_identifier, Signal::SIGKILL)
}

#[cfg(unix)]
pub(super) fn signal_process_group(process_identifier: Option<u32>, signal: Signal) -> Result<(), CommandError> {
    let Some(process_identifier) = process_identifier else {
        return Ok(());
    };

    let process_group_identifier = i32::try_from(process_identifier)
        .map_err(|_| CommandError::Termination("process identifier is too large".into()))?;

    match killpg(Pid::from_raw(process_group_identifier), signal) {
        Ok(()) | Err(Errno::ESRCH) => Ok(()),
        Err(error) => Err(CommandError::Termination(error.to_string())),
    }
}

#[cfg(all(not(unix), not(windows)))]
pub(super) async fn terminate_process_tree(
    _process_identifier: Option<u32>,
    child_process: &mut Child,
) -> Result<(), CommandError> {
    child_process
        .kill()
        .await
        .map_err(|error| CommandError::Termination(error.to_string()))
}

#[cfg(all(not(unix), not(windows)))]
pub(super) fn terminate_remaining_descendants(_process_identifier: Option<u32>) -> Result<(), CommandError> {
    Ok(())
}

#[cfg(unix)]
pub(super) fn trusted_executable_directories() -> Vec<PathBuf> {
    ["/usr/local/bin", "/usr/bin", "/bin"]
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

#[cfg(windows)]
pub(super) fn trusted_executable_directories() -> Vec<PathBuf> {
    env::var_os("SystemRoot").map_or_else(Vec::new, |system_root| {
        vec![PathBuf::from(system_root).join("System32")]
    })
}

pub(super) fn default_system_directories() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        return ["/usr", "/bin", "/lib", "/lib64", "/etc"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
    }

    #[cfg(target_os = "macos")]
    {
        return ["/System", "/usr", "/bin", "/sbin"]
            .into_iter()
            .map(PathBuf::from)
            .collect();
    }

    #[cfg(windows)]
    {
        return trusted_executable_directories();
    }

    #[allow(unreachable_code)]
    Vec::new()
}
