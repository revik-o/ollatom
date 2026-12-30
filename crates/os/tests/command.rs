use os::{CommandError, execute_command};
#[cfg(any(unix, windows))]
use os::{CommandInvocation, SandboxNetworkPolicy, execute_sandboxed_command, prepare_sandboxed_command};
#[cfg(windows)]
use std::{collections::BTreeMap, ffi::OsString, path::PathBuf, time::Duration};
#[cfg(unix)]
use std::{collections::BTreeMap, ffi::OsString, process::Command as ProcessCommand, sync::OnceLock, time::Duration};
#[cfg(unix)]
use std::{io::ErrorKind, path::Path};
#[cfg(unix)]
use tokio::time::{sleep, timeout as with_timeout};

#[cfg(unix)]
async fn file_appears_within(file_path: &Path, timeout: Duration) -> bool {
    wait_for_condition(timeout, || file_path.exists()).await
}

#[cfg(unix)]
async fn wait_for_condition<Condition>(timeout: Duration, mut condition: Condition) -> bool
where
    Condition: FnMut() -> bool,
{
    with_timeout(timeout, async {
        loop {
            if condition() {
                break;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .is_ok()
}

#[cfg(unix)]
fn sandbox_backend_can_launch() -> bool {
    static BACKEND_CAN_LAUNCH: OnceLock<bool> = OnceLock::new();
    *BACKEND_CAN_LAUNCH.get_or_init(|| {
        #[cfg(target_os = "linux")]
        let probe_result = {
            let mut process = ProcessCommand::new("/usr/bin/bwrap");
            process.args(["--unshare-all", "--proc", "/proc", "--dev", "/dev"]);

            for directory in ["/usr", "/bin", "/lib", "/lib64"] {
                if Path::new(directory).is_dir() {
                    process.args(["--ro-bind", directory, directory]);
                }
            }

            process.arg("/usr/bin/true").output()
        };

        #[cfg(target_os = "macos")]
        let probe_result = ProcessCommand::new("/usr/bin/sandbox-exec")
            .args(["-p", "(version 1) (allow default)", "/usr/bin/true"])
            .output();

        match probe_result {
            Ok(output) => {
                assert!(
                    output.status.success(),
                    "sandbox backend probe failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                true
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                eprintln!("sandbox backend is unavailable: {error}");
                false
            }
            Err(error) => panic!("sandbox backend probe failed: {error}"),
        }
    })
}

#[path = "command/process_lifecycle.rs"]
mod process_lifecycle;

#[path = "command/sandbox_and_platform.rs"]
mod sandbox_and_platform;
