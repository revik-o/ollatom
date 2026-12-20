use std::sync::atomic::{AtomicU64, Ordering};

pub fn allocate_monotonic_identifier(counter: &AtomicU64) -> Option<u64> {
    counter
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            (current != 0).then(|| current.wrapping_add(1))
        })
        .ok()
}
