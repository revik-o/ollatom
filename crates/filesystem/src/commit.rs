use crate::AtomicCommitStatus;
use tokio::sync::watch;

#[derive(Clone, Debug)]
pub struct CommitCompletion {
    receiver: watch::Receiver<AtomicCommitStatus>,
    disconnected_message: &'static str,
}

impl CommitCompletion {
    pub fn channel(disconnected_message: &'static str) -> (watch::Sender<AtomicCommitStatus>, Self) {
        let (sender, receiver) = watch::channel(AtomicCommitStatus::Pending);
        (
            sender,
            Self {
                receiver,
                disconnected_message,
            },
        )
    }

    pub fn status(&self) -> AtomicCommitStatus {
        let disconnected = self.receiver.has_changed().is_err();
        let status = self.receiver.borrow().clone();

        if disconnected && status == AtomicCommitStatus::Pending {
            AtomicCommitStatus::Failed(self.disconnected_message.into())
        } else {
            status
        }
    }

    pub async fn wait(mut self) -> AtomicCommitStatus {
        loop {
            let status = self.status();

            if status != AtomicCommitStatus::Pending {
                return status;
            }

            if self.receiver.changed().await.is_err() {
                return self.status();
            }
        }
    }
}
