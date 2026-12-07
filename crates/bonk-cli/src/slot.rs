use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Default)]
pub(crate) struct JobSlot(Arc<AtomicBool>);

impl JobSlot {
    pub(crate) fn is_busy(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub(crate) fn try_acquire(&self) -> Option<SlotGuard> {
        self.0
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| SlotGuard(Arc::clone(&self.0)))
    }
}

/// Released on drop, even if the operation panics.
pub(crate) struct SlotGuard(Arc<AtomicBool>);

impl SlotGuard {
    /// Released before `respond` runs: the client that reads the response may send its next request at once.
    pub(crate) fn release_then<R>(self, respond: impl FnOnce() -> R) -> R {
        drop(self);
        respond()
    }
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    type TestResult = Result<(), &'static str>;

    #[test]
    fn taken_slot_refuses_the_next() {
        let slot = JobSlot::default();
        let guard = slot.try_acquire();
        assert!(guard.is_some() && slot.is_busy());
        assert!(slot.try_acquire().is_none());
    }

    #[test]
    fn slot_is_released_on_drop() {
        let slot = JobSlot::default();
        drop(slot.try_acquire());
        assert!(!slot.is_busy());
        assert!(slot.try_acquire().is_some());
    }

    #[test]
    fn answer_leaves_after_the_release() -> TestResult {
        let slot = JobSlot::default();
        let guard = slot.try_acquire().ok_or("free slot expected")?;
        let got = guard.release_then(|| slot.try_acquire().is_some());
        assert!(got);
        Ok(())
    }

    #[test]
    fn panicking_operation_releases_the_slot() -> TestResult {
        let slot = JobSlot::default();
        let guard = slot.try_acquire().ok_or("free slot expected")?;
        let handle = std::thread::spawn(move || {
            let _owned = guard;
            panic!("operation interrupted");
        });
        assert!(handle.join().is_err());
        assert!(!slot.is_busy());
        Ok(())
    }

    #[test]
    fn only_one_concurrent_request_gets_the_slot() -> TestResult {
        let slot = JobSlot::default();
        let start = Arc::new(Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let (slot, start) = (slot.clone(), Arc::clone(&start));
                std::thread::spawn(move || {
                    start.wait();
                    slot.try_acquire()
                })
            })
            .collect();
        // Guards stay alive until counting ends: a late loser must not find the slot the winner released.
        let mut results = Vec::new();
        for handle in handles {
            results.push(handle.join().map_err(|_| "thread panicked")?);
        }
        let winners = results.iter().filter(|r| r.is_some()).count();
        assert_eq!(winners, 1);
        Ok(())
    }
}
