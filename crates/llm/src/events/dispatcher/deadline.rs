use super::{DispatchState, EventDispatcher, RunEventSink, SequencedEvent};
use crate::LlmError;
use std::sync::Arc;
use std::time::Duration;
use tokio::{
    sync::MutexGuard,
    time::{Instant, timeout as with_timeout},
};

impl EventDispatcher {
    pub(super) fn event_delivery_deadline(&self, event_is_terminal: bool) -> Option<Instant> {
        let delivery_deadline = Instant::now().checked_add(self.event_delivery_timeout);
        match (delivery_deadline, self.overall_deadline, event_is_terminal) {
            (Some(delivery_deadline), Some(overall_deadline), false) => Some(delivery_deadline.min(overall_deadline)),
            (None, Some(overall_deadline), false) => Some(overall_deadline),
            _ => delivery_deadline,
        }
    }

    pub(super) async fn lock_for_event_delivery(
        &self,
        event_delivery_deadline: Option<Instant>,
        event_is_terminal: bool,
    ) -> Result<MutexGuard<'_, DispatchState>, LlmError> {
        let timeout = self.remaining_event_delivery_time(event_delivery_deadline);

        if timeout.is_zero() {
            return Err(self.event_delivery_timeout_error(event_is_terminal, "waiting for dispatcher state"));
        }

        with_timeout(timeout, self.state.lock())
            .await
            .map_err(|_| self.event_delivery_timeout_error(event_is_terminal, "waiting for dispatcher state"))
    }

    pub(super) async fn persist_before_deadline(
        &self,
        event_sink: &Arc<dyn RunEventSink>,
        event: SequencedEvent,
        event_delivery_deadline: Option<Instant>,
        event_is_terminal: bool,
    ) -> Result<(), LlmError> {
        let timeout = self.remaining_event_delivery_time(event_delivery_deadline);

        if timeout.is_zero() {
            return Err(self.event_delivery_timeout_error(event_is_terminal, "persisting a run event"));
        }

        match with_timeout(timeout, event_sink.persist(event)).await {
            Ok(result) => result,
            Err(_) => Err(self.event_delivery_timeout_error(event_is_terminal, "persisting a run event")),
        }
    }

    fn remaining_event_delivery_time(&self, event_delivery_deadline: Option<Instant>) -> Duration {
        event_delivery_deadline.map_or(self.event_delivery_timeout, |deadline| {
            deadline.saturating_duration_since(Instant::now())
        })
    }

    fn event_delivery_timeout_error(&self, event_is_terminal: bool, operation: &str) -> LlmError {
        if !event_is_terminal && self.overall_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            LlmError::Timeout(format!("overall run deadline expired while {operation}"))
        } else {
            LlmError::EventSink(format!(
                "event delivery exceeded {:?} while {operation}",
                self.event_delivery_timeout
            ))
        }
    }
}
