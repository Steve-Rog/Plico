//! Show / hide bookkeeping for a shelf that slides away before it really hides.
//!
//! Every show and hide takes a new generation. A hide also records its generation as the pending
//! one; the shelf is "hiding" while that pending hide is still the latest event, so a show (or
//! another hide) that comes in between ends it without a second flag to keep in sync.

use std::sync::atomic::{AtomicU64, Ordering};

/// No hide pending; generations start at 1.
const NO_PENDING_HIDE: u64 = 0;

pub struct SlideState {
    generation: AtomicU64,
    pending_hide: AtomicU64,
}

impl SlideState {
    pub const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
            pending_hide: AtomicU64::new(NO_PENDING_HIDE),
        }
    }

    /// Starts a show: cancels a pending hide. Returns the show's generation.
    pub fn begin_show(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Starts a hide that finishes later with [`Self::finish_hide`]. Returns its generation.
    pub fn begin_hide(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.pending_hide.store(generation, Ordering::SeqCst);
        generation
    }

    /// Takes a generation for a hide that happens at once (nothing to wait for).
    pub fn hide_now(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Whether `generation` is still the latest show or hide.
    pub fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    /// Whether a hide is pending and nothing came after it.
    pub fn is_hiding(&self) -> bool {
        let pending = self.pending_hide.load(Ordering::SeqCst);
        pending != NO_PENDING_HIDE && self.is_current(pending)
    }

    /// Ends the pending hide `generation` (done or failed); a newer hide is left alone.
    pub fn finish_hide(&self, generation: u64) {
        let _ = self.pending_hide.compare_exchange(
            generation,
            NO_PENDING_HIDE,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hide_is_pending_until_finished() {
        let state = SlideState::new();
        let hide = state.begin_hide();

        assert!(state.is_hiding());
        assert!(state.is_current(hide));

        state.finish_hide(hide);
        assert!(!state.is_hiding());
    }

    #[test]
    fn show_during_hide_cancels_it() {
        let state = SlideState::new();
        let hide = state.begin_hide();
        state.begin_show();

        assert!(!state.is_hiding());
        assert!(!state.is_current(hide));
    }

    #[test]
    fn show_between_hide_generation_and_pending_store_does_not_stick() {
        // Interleaving on two threads: hide takes g1, show takes g2, hide records g1 as pending.
        let state = SlideState::new();
        let hide = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        state.begin_show();
        state.pending_hide.store(hide, Ordering::SeqCst);

        assert!(!state.is_hiding());
    }

    #[test]
    fn show_then_hide_makes_the_show_stale() {
        let state = SlideState::new();
        let show = state.begin_show();
        let hide = state.begin_hide();

        assert!(!state.is_current(show));
        assert!(state.is_current(hide));
    }

    #[test]
    fn finishing_an_old_hide_keeps_a_newer_one() {
        let state = SlideState::new();
        let old = state.begin_hide();
        let new = state.begin_hide();
        state.finish_hide(old);

        assert!(state.is_hiding());
        assert!(state.is_current(new));
    }

    #[test]
    fn immediate_hide_is_never_pending() {
        let state = SlideState::new();
        let hide = state.hide_now();

        assert!(!state.is_hiding());
        assert!(state.is_current(hide));
    }
}
