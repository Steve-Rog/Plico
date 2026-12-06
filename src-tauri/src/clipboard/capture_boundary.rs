use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::read::ClipboardReader;

#[derive(Debug, Default)]
struct CaptureState {
    paused: bool,
    data_changes: usize,
    filing_pauses: usize,
    generation: u64,
    ignored_sequence: Option<i64>,
}

/// Gates new callbacks and invalidates queued automatic filing across pause and database changes.
#[derive(Debug, Default, Clone)]
pub struct WatcherPause(Arc<Mutex<CaptureState>>);

impl WatcherPause {
    fn state(&self) -> MutexGuard<'_, CaptureState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The tray reflects explicit user pause independently of temporary data-operation guards.
    pub fn is_user_paused(&self) -> bool {
        self.state().paused
    }

    /// Changes the tray pause without affecting an in-progress database change.
    pub fn set_paused(&self, paused: bool) {
        let mut state = self.state();
        if state.paused != paused {
            state.paused = paused;
            state.generation = state.generation.wrapping_add(1);
            if !paused && state.filing_pauses == 0 {
                state.ignored_sequence = Some(ClipboardReader::change_count());
            }
        }
    }

    pub(super) fn set_startup_sequence(&self, sequence: i64) {
        self.state().ignored_sequence = Some(sequence);
    }

    /// Captures the active generation before any clipboard read.
    pub(super) fn active_generation(&self) -> Option<u64> {
        let state = self.state();
        (!state.paused && state.data_changes == 0).then_some(state.generation)
    }

    /// Requires the original generation and a stable, new sequence for automatic filing.
    pub(super) fn filing_generation(
        &self,
        generation: u64,
        before: i64,
        after: i64,
    ) -> Option<u64> {
        let state = self.state();
        (!state.paused
            && state.filing_pauses == 0
            && state.generation == generation
            && before == after
            && state.ignored_sequence != Some(after))
        .then_some(generation)
    }

    pub(super) fn allows_filing(&self, generation: u64) -> bool {
        let state = self.state();
        !state.paused && state.filing_pauses == 0 && state.generation == generation
    }

    /// Suspends History and filing during a destructive restore or storage move.
    pub(crate) fn pause_for_data_change(&self) -> DataChangePause {
        self.pause_for_operation(true)
    }

    /// Preserves History capture during an additive import while suspending automatic filing.
    pub(crate) fn pause_filing(&self) -> DataChangePause {
        self.pause_for_operation(false)
    }

    /// Invalidates queued filing and optionally pauses History until the operation ends.
    fn pause_for_operation(&self, pauses_history: bool) -> DataChangePause {
        let mut state = self.state();
        state.filing_pauses += 1;
        state.data_changes += usize::from(pauses_history);
        state.generation = state.generation.wrapping_add(1);
        DataChangePause {
            watcher: self.clone(),
            pauses_history,
        }
    }
}

pub(crate) struct DataChangePause {
    watcher: WatcherPause,
    pauses_history: bool,
}

impl Drop for DataChangePause {
    fn drop(&mut self) {
        let mut state = self.watcher.state();
        state.filing_pauses -= 1;
        state.data_changes -= usize::from(self.pauses_history);
        if state.filing_pauses == 0 {
            state.generation = state.generation.wrapping_add(1);
            if !state.paused {
                state.ignored_sequence = Some(ClipboardReader::change_count());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_stable_sequence_can_file() {
        let pause = WatcherPause::default();
        pause.set_startup_sequence(6);
        let admitted = pause.active_generation().unwrap();

        assert_eq!(pause.filing_generation(admitted, 6, 6), None);
        assert_eq!(pause.filing_generation(admitted, 7, 8), None);
        let queued = pause.filing_generation(admitted, 8, 8).unwrap();
        assert!(pause.allows_filing(queued));

        let merge = pause.pause_for_data_change();
        let second_import = pause.pause_for_data_change();
        assert!(pause.active_generation().is_none());
        assert!(!pause.is_user_paused());
        assert_eq!(pause.filing_generation(admitted, 9, 9), None);
        assert!(!pause.allows_filing(queued));
        drop(merge);
        assert!(pause.active_generation().is_none());
        drop(second_import);

        // A pre-import read can finish after resume, even if its sequence wasn't the one
        // sampled on resume. It may never adopt the new generation.
        let resume_sequence = pause.state().ignored_sequence.unwrap();
        let resumed = pause.active_generation().unwrap();
        let next = resume_sequence + 1;
        assert_eq!(pause.filing_generation(admitted, next, next), None);
        assert_eq!(
            pause.filing_generation(resumed, resume_sequence, resume_sequence),
            None
        );
        assert_eq!(pause.filing_generation(resumed, next, next), Some(resumed));
        assert!(!pause.allows_filing(queued));
    }
    #[test]
    fn merge_allows_history_and_invalidates_filing_until_after_resume() {
        let pause = WatcherPause::default();
        pause.set_startup_sequence(6);
        let before = pause.active_generation().unwrap();
        let merge = pause.pause_filing();
        let during = pause.active_generation().unwrap();
        assert_ne!(before, during);
        assert!(pause.filing_generation(during, 8, 8).is_none());
        assert!(!pause.allows_filing(before));

        let move_data = pause.pause_for_data_change();
        assert!(pause.active_generation().is_none());
        drop(move_data);
        assert!(pause.active_generation().is_some());
        assert!(!pause.allows_filing(during));
        drop(merge);

        let after = pause.active_generation().unwrap();
        let sequence = pause.state().ignored_sequence.unwrap();
        assert!(pause
            .filing_generation(during, sequence + 1, sequence + 1)
            .is_none());
        assert!(pause.filing_generation(after, sequence, sequence).is_none());
        assert!(pause
            .filing_generation(after, sequence + 1, sequence + 1)
            .is_some());
    }
}
