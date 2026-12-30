use crate::{LlmError, LlmRunOutcome, RunEventStream, RunId, StopHandle};
use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::task::JoinHandle;

pub struct LlmRun {
    pub(crate) id: RunId,
    pub(crate) stop_handle: StopHandle,
    pub(crate) outcome_future: Pin<Box<dyn Future<Output = Result<LlmRunOutcome, LlmError>> + Send>>,
    pub(crate) event_stream: Option<RunEventStream>,
    pub(crate) finished: bool,
    pub(crate) detached: bool,
    pub(crate) _execution_task: JoinHandle<()>,
}

impl LlmRun {
    pub fn id(&self) -> RunId {
        self.id
    }

    pub fn stop_handle(&self) -> StopHandle {
        self.stop_handle.clone()
    }

    pub fn event_stream(&mut self) -> Option<&mut RunEventStream> {
        self.event_stream.as_mut()
    }

    pub fn take_event_stream(&mut self) -> Option<RunEventStream> {
        self.event_stream.take()
    }

    pub fn detach(mut self) -> Result<RunId, LlmError> {
        self.detached = true;
        Ok(self.id)
    }
}

impl Future for LlmRun {
    type Output = Result<LlmRunOutcome, LlmError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        match self.outcome_future.as_mut().poll(context) {
            Poll::Ready(output) => {
                self.finished = true;
                Poll::Ready(output)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for LlmRun {
    fn drop(&mut self) {
        if !self.finished && !self.detached {
            self.stop_handle.stop();
        }
    }
}
