#[cfg(target_os = "linux")]
use super::gtk::window_controls_side;
use super::{AppContext, Arc, BackdropKind, Mutex, StartupResources, StartupSnapshot, StartupState};
use tokio::sync::watch::Sender;

impl StartupState {
    pub(crate) fn new(snapshot: StartupSnapshot) -> Self {
        Self {
            resources: Sender::new(None),
            snapshot: Mutex::new(snapshot),
        }
    }

    pub async fn resources(&self) -> StartupResources {
        let mut receiver = self.resources.subscribe();
        let ready = receiver
            .wait_for(Option::is_some)
            .await
            .map_err(|error| error.to_string())?;
        ready
            .clone()
            .ok_or_else(|| "startup resources unavailable".to_owned())?
    }

    pub(crate) fn complete_resources(&self, value: Result<AppContext, String>) {
        self.resources.send_if_modified(|resources| {
            if resources.is_some() {
                return false;
            }
            *resources = Some(value.map(Arc::new));
            true
        });
    }

    pub(super) fn snapshot(&self) -> Result<StartupSnapshot, String> {
        self.snapshot
            .lock()
            .map(|value| value.clone())
            .map_err(|_| "window startup state is unavailable".to_owned())
    }

    pub(super) fn update_backdrop(&self, backdrop: BackdropKind) -> Result<StartupSnapshot, String> {
        let mut snapshot = self
            .snapshot
            .lock()
            .map_err(|_| "window startup state is unavailable".to_owned())?;

        snapshot.backdrop = backdrop;

        Ok(snapshot.clone())
    }

    #[cfg(target_os = "linux")]
    pub(super) fn update_linux_controls(
        &self,
        left_control_count: usize,
        controls: Vec<String>,
    ) -> Result<StartupSnapshot, String> {
        let mut snapshot = self
            .snapshot
            .lock()
            .map_err(|_| "window startup state is unavailable".to_owned())?;

        snapshot.chrome.left_control_count = left_control_count;
        snapshot.chrome.controls_side = window_controls_side(left_control_count);
        snapshot.chrome.controls = controls;

        Ok(snapshot.clone())
    }
}
