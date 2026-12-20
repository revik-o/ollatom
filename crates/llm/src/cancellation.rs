use std::{future::Future, time::Duration};
use tokio::sync::watch;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlledFutureOutcome<OutputValue> {
    Completed(OutputValue),
    Cancelled,
    TimedOut,
}

#[derive(Clone, Debug)]
pub struct StopToken {
    receiver: watch::Receiver<bool>,
}

#[derive(Clone, Debug)]
pub struct StopHandle {
    sender: watch::Sender<bool>,
}

impl StopToken {
    pub fn is_stopped(&self) -> bool {
        *self.receiver.borrow()
    }

    pub async fn cancelled(&self) {
        if self.is_stopped() {
            return;
        }

        let mut receiver = self.receiver.clone();

        while receiver.changed().await.is_ok() {
            if *receiver.borrow() {
                return;
            }
        }
    }

    pub async fn run_until_cancelled<OutputValue, Operation>(
        &self,
        operation: Operation,
    ) -> ControlledFutureOutcome<OutputValue>
    where
        Operation: Future<Output = OutputValue>,
    {
        self.run_until_cancelled_or_optional_timeout(None, operation).await
    }

    pub async fn run_until_cancelled_or_timeout<OutputValue, Operation>(
        &self,
        timeout_duration: Duration,
        operation: Operation,
    ) -> ControlledFutureOutcome<OutputValue>
    where
        Operation: Future<Output = OutputValue>,
    {
        self.run_until_cancelled_or_optional_timeout(Some(timeout_duration), operation)
            .await
    }

    pub async fn run_until_cancelled_or_optional_timeout<T, Operation>(
        &self,
        timeout: Option<Duration>,
        operation: Operation,
    ) -> ControlledFutureOutcome<T>
    where
        Operation: Future<Output = T>,
    {
        let deadline = async {
            match timeout {
                Some(duration) => tokio::time::sleep(duration).await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::pin!(operation);

        tokio::select! {
            biased;
            () = self.cancelled() => ControlledFutureOutcome::Cancelled,
            () = deadline => ControlledFutureOutcome::TimedOut,
            output = &mut operation => ControlledFutureOutcome::Completed(output),
        }
    }
    pub(crate) async fn await_unless_stopped<T>(
        &self,
        operation: impl Future<Output = T>,
    ) -> Result<T, crate::LlmError> {
        match self.run_until_cancelled(operation).await {
            ControlledFutureOutcome::Completed(value) => Ok(value),
            ControlledFutureOutcome::Cancelled => Err(crate::LlmError::Cancelled),
            ControlledFutureOutcome::TimedOut => unreachable!(),
        }
    }
}

impl StopHandle {
    pub fn stop(&self) {
        self.sender.send_if_modified(|stopped| {
            if *stopped {
                false
            } else {
                *stopped = true;
                true
            }
        });
    }

    pub fn is_stopped(&self) -> bool {
        *self.sender.borrow()
    }
}
pub(crate) fn stop_pair() -> (StopToken, StopHandle) {
    let (sender, receiver) = watch::channel(false);

    (StopToken { receiver }, StopHandle { sender })
}

pub(crate) struct StopOnDrop(StopHandle);

impl StopOnDrop {
    pub fn new(handle: StopHandle) -> Self {
        Self(handle)
    }

    pub fn stop(&self) {
        self.0.stop();
    }
}

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.stop();
    }
}
