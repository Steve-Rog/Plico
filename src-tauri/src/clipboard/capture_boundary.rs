use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, Local};

use crate::core::sync::LockExt;

use super::pause::PauseStatus;
use super::read::ClipboardReader;

#[derive(Debug, Default)]
struct CaptureState {
    paused: bool,
    /// When a timed user pause ends.
    paused_until: Option<DateTime<Local>>,
    data_changes: usize,
    filing_pauses: usize,
    generation: u64,
    ignored_sequence: Option<i64>,
}

impl CaptureState {
    fn set_user_pause(&mut self, next: PauseStatus) {
        self.paused_until = next.until;
        if self.paused == next.paused {
            return;
        }
        self.paused = next.paused;
        self.generation = self.generation.wrapping_add(1);
        if !next.paused && self.filing_pauses == 0 {
            self.ignored_sequence = Some(ClipboardReader::change_count());
        }
    }
}

/// Gates new callbacks and invalidates queued automatic filing across pause and database changes.
#[derive(Debug, Default, Clone)]
pub struct WatcherPause(Arc<Mutex<CaptureState>>);

impl WatcherPause {
    fn state(&self) -> MutexGuard<'_, CaptureState> {
        self.0.lock_or_recover()
    }

    /// The tray reflects explicit user pause independently of temporary data-operation guards.
    pub fn is_user_paused(&self) -> bool {
        self.state().paused
    }

    /// The user's pause and its end, for the tray panel.
    pub(super) fn user_pause(&self) -> PauseStatus {
        let state = self.state();
        PauseStatus {
            paused: state.paused,
            until: state.paused_until,
        }
    }

    /// Changes the user's pause without affecting an in-progress database change.
    pub(super) fn set_user_pause(&self, next: PauseStatus) {
        self.state().set_user_pause(next);
    }

    /// Ends the timed pause that finishes at `until`; `false` when it was ended or replaced.
    pub(super) fn end_user_pause(&self, until: DateTime<Local>) -> bool {
        let mut state = self.state();
        if state.paused_until != Some(until) {
            return false;
        }
        state.set_user_pause(PauseStatus::default());
        true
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
    fn a_timed_pause_ends_only_itself() {
        let pause = WatcherPause::default();
        let first = Local::now();
        let second = first + chrono::TimeDelta::hours(1);
        let timed = |until| PauseStatus {
            paused: true,
            until: Some(until),
        };

        pause.set_user_pause(timed(first));
        assert!(pause.active_generation().is_none());
        pause.set_user_pause(timed(second));
        assert!(!pause.end_user_pause(first));
        assert!(pause.is_user_paused());
        assert!(pause.end_user_pause(second));
        assert!(pause.active_generation().is_some());
        assert_eq!(pause.user_pause(), PauseStatus::default());
    }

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
