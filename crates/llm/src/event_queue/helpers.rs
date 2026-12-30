use super::*;
use serde_json::to_writer;
use std::io::{self, Write};

pub(super) fn coalesce_delta(state: &mut QueueState, event: &SequencedEvent) -> bool {
    let Some(delta) = delta_text(&event.event) else {
        return false;
    };

    if let Some(RunStreamItem::Event(previous)) = state.items.back().map(|queued| &queued.item)
        && same_delta_kind(&previous.event, &event.event)
    {
        return replace_event_with_coalesced(state, event);
    }

    let Some(QueuedItem {
        item: RunStreamItem::CoalescedDelta(coalesced),
        bytes,
    }) = state.items.back_mut()
    else {
        return false;
    };

    if !same_delta_kind(&coalesced.event, &event.event) {
        return false;
    }

    let Some(existing_delta) = delta_text_mut(&mut coalesced.event) else {
        return false;
    };

    if existing_delta.len().saturating_add(delta.len()) > MAXIMUM_COALESCED_DELTA_BYTES {
        return false;
    }

    let additional_bytes = delta.len().saturating_mul(6).saturating_add(20);

    if state.estimated_bytes.saturating_add(additional_bytes) > MAXIMUM_QUEUE_BYTES {
        return false;
    }

    existing_delta.push_str(delta);
    coalesced.last_sequence = event.sequence;
    *bytes = bytes.saturating_add(additional_bytes);
    state.estimated_bytes = state.estimated_bytes.saturating_add(additional_bytes);

    true
}

fn replace_event_with_coalesced(state: &mut QueueState, event: &SequencedEvent) -> bool {
    let Some(RunStreamItem::Event(previous)) = state.items.back().map(|queued| &queued.item) else {
        return false;
    };

    let (Some(previous_delta), Some(delta)) = (delta_text(&previous.event), delta_text(&event.event)) else {
        return false;
    };

    if previous_delta.len().saturating_add(delta.len()) > MAXIMUM_COALESCED_DELTA_BYTES {
        return false;
    }

    let first_sequence = previous.sequence;
    let mut combined_event = previous.event.clone();

    if let Some(combined_delta) = delta_text_mut(&mut combined_event) {
        combined_delta.push_str(delta);
    }

    let item = RunStreamItem::CoalescedDelta(CoalescedRunDelta {
        first_sequence,
        last_sequence: event.sequence,
        event: combined_event,
    });
    let item_bytes = item_size(&item);
    let previous_bytes = state.items.back().map_or(0, |queued| queued.bytes);
    let estimated_bytes = state
        .estimated_bytes
        .saturating_sub(previous_bytes)
        .saturating_add(item_bytes);

    if estimated_bytes > MAXIMUM_QUEUE_BYTES {
        return false;
    }

    state.items.pop_back();
    state.estimated_bytes = estimated_bytes;
    state.items.push_back(QueuedItem {
        item,
        bytes: item_bytes,
    });

    true
}

pub(super) fn push_bounded(state: &mut QueueState, mut item: RunStreamItem) {
    let mut item_bytes = item_size(&item);

    if item_bytes > MAXIMUM_QUEUE_BYTES {
        let Some(range) = sequence_range(&item) else {
            return;
        };
        item = lag_item(range);
        item_bytes = item_size(&item);
    }

    let mut missing_range: Option<(u64, u64, u64)> = None;
    loop {
        let lag_bytes = missing_range.map_or(0, |range| item_size(&lag_item(range)));
        let lag_count = usize::from(missing_range.is_some());

        if state.items.len().saturating_add(1).saturating_add(lag_count) <= MAXIMUM_QUEUE_ITEMS
            && state
                .estimated_bytes
                .saturating_add(item_bytes)
                .saturating_add(lag_bytes)
                <= MAXIMUM_QUEUE_BYTES
        {
            break;
        }

        let Some(evicted) = state.items.pop_front() else {
            if let Some(range) = sequence_range(&item) {
                merge_missing_range(&mut missing_range, range);
                item = lag_item(missing_range.expect("a missing range was just recorded"));
                item_bytes = item_size(&item);
                missing_range = None;
            }

            break;
        };
        state.estimated_bytes = state.estimated_bytes.saturating_sub(evicted.bytes);

        if let Some(range) = sequence_range(&evicted.item) {
            merge_missing_range(&mut missing_range, range);
        }
    }

    if let Some(range) = missing_range {
        let lag = lag_item(range);
        let bytes = item_size(&lag);
        state.estimated_bytes = state.estimated_bytes.saturating_add(bytes);
        state.items.push_front(QueuedItem { item: lag, bytes });
    }

    state.estimated_bytes = state.estimated_bytes.saturating_add(item_bytes);
    state.items.push_back(QueuedItem {
        item,
        bytes: item_bytes,
    });
}

fn lag_item((first, last, count): (u64, u64, u64)) -> RunStreamItem {
    RunStreamItem::Lagged(RunStreamLag {
        first_missing_sequence: first,
        last_missing_sequence: last,
        missing_event_count: count,
    })
}

fn merge_missing_range(missing_range: &mut Option<(u64, u64, u64)>, (first, last, count): (u64, u64, u64)) {
    *missing_range = Some(match *missing_range {
        Some((existing_first, _, existing_count)) => (existing_first, last, existing_count.saturating_add(count)),
        None => (first, last, count),
    });
}

fn sequence_range(item: &RunStreamItem) -> Option<(u64, u64, u64)> {
    match item {
        RunStreamItem::Event(event) => Some((event.sequence, event.sequence, 1)),
        RunStreamItem::CoalescedDelta(delta) => Some((
            delta.first_sequence,
            delta.last_sequence,
            delta
                .last_sequence
                .saturating_sub(delta.first_sequence)
                .saturating_add(1),
        )),
        RunStreamItem::Lagged(lag) => Some((
            lag.first_missing_sequence,
            lag.last_missing_sequence,
            lag.missing_event_count,
        )),
        RunStreamItem::DeliveryFailed(_) => None,
    }
}

pub(super) fn item_size(item: &RunStreamItem) -> usize {
    struct ByteCounter(usize);

    impl Write for ByteCounter {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 = self.0.saturating_add(bytes.len());
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut counter = ByteCounter(0);
    to_writer(&mut counter, item).map_or(MAXIMUM_QUEUE_BYTES, |()| counter.0)
}

fn same_delta_kind(left: &RunEvent, right: &RunEvent) -> bool {
    matches!(
        (left, right),
        (RunEvent::ResponseDelta(_), RunEvent::ResponseDelta(_))
            | (RunEvent::ReasoningSummaryDelta(_), RunEvent::ReasoningSummaryDelta(_))
            | (RunEvent::ModelTraceDelta(_), RunEvent::ModelTraceDelta(_))
    )
}

fn delta_text(event: &RunEvent) -> Option<&str> {
    match event {
        RunEvent::ResponseDelta(delta) | RunEvent::ReasoningSummaryDelta(delta) | RunEvent::ModelTraceDelta(delta) => {
            Some(delta)
        }
        _ => None,
    }
}

fn delta_text_mut(event: &mut RunEvent) -> Option<&mut String> {
    match event {
        RunEvent::ResponseDelta(delta) | RunEvent::ReasoningSummaryDelta(delta) | RunEvent::ModelTraceDelta(delta) => {
            Some(delta)
        }
        _ => None,
    }
}
