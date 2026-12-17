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
    #[cfg_attr(
        not(target_os = "windows"),
        allow(dead_code, reason = "used only on Windows")
    )]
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

/// A CSS-style `cubic-bezier(x1, y1, x2, y2)` timing curve from (0, 0) to (1, 1). Used by the
/// Windows slide; AppKit animates the macOS one with its own timing function.
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
#[derive(Clone, Copy, Debug)]
pub struct CubicBezier {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
impl CubicBezier {
    /// One axis of the curve at parameter `t`, for control points `p1` and `p2`.
    fn axis(t: f64, p1: f64, p2: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    }

    /// Derivative of [`Self::axis`] at `t`.
    fn axis_slope(t: f64, p1: f64, p2: f64) -> f64 {
        let u = 1.0 - t;
        3.0 * u * u * p1 + 6.0 * u * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
    }

    /// The eased progress for a linear progress `x` in `[0, 1]`: solves the curve's x for its
    /// parameter (Newton, then bisection when the slope is too flat) and returns its y.
    pub fn ease(&self, x: f64) -> f64 {
        let x = x.clamp(0.0, 1.0);
        if x == 0.0 || x == 1.0 {
            return x;
        }

        let mut t = x;
        for _ in 0..8 {
            let error = Self::axis(t, self.x1, self.x2) - x;
            if error.abs() < 1e-6 {
                return Self::axis(t, self.y1, self.y2);
            }
            let slope = Self::axis_slope(t, self.x1, self.x2);
            if slope.abs() < 1e-6 {
                break;
            }
            t = (t - error / slope).clamp(0.0, 1.0);
        }

        let (mut low, mut high) = (0.0, 1.0);
        t = x;
        for _ in 0..32 {
            let value = Self::axis(t, self.x1, self.x2);
            if (value - x).abs() < 1e-6 {
                break;
            }
            if value < x {
                low = t;
            } else {
                high = t;
            }
            t = (low + high) / 2.0;
        }

        Self::axis(t, self.y1, self.y2)
    }
}

/// The shelf's open curve, the same as the macOS slide: fast start, long soft landing.
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
pub const OPEN_CURVE: CubicBezier = CubicBezier {
    x1: 0.2,
    y1: 0.8,
    x2: 0.2,
    y2: 1.0,
};

/// The shelf's close curve: CSS `ease-in`, it accelerates away.
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
pub const CLOSE_CURVE: CubicBezier = CubicBezier {
    x1: 0.42,
    y1: 0.0,
    x2: 1.0,
    y2: 1.0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_and_end_on_their_ends() {
        for curve in [OPEN_CURVE, CLOSE_CURVE] {
            assert_eq!(curve.ease(0.0), 0.0);
            assert_eq!(curve.ease(1.0), 1.0);
            assert_eq!(curve.ease(-0.5), 0.0);
            assert_eq!(curve.ease(1.5), 1.0);
        }
    }

    #[test]
    fn curves_never_go_back() {
        for curve in [OPEN_CURVE, CLOSE_CURVE] {
            let mut previous = 0.0;
            for step in 1..=100 {
                let value = curve.ease(f64::from(step) / 100.0);
                assert!(value + 1e-9 >= previous, "{curve:?} went back at {step}");
                previous = value;
            }
        }
    }

    #[test]
    fn open_curve_is_mostly_done_early_and_close_curve_starts_slow() {
        assert!(OPEN_CURVE.ease(0.3) > 0.7);
        assert!(CLOSE_CURVE.ease(0.3) < 0.2);
    }

    #[test]
    fn linear_curve_is_the_identity() {
        let linear = CubicBezier {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        };
        for step in 0..=10 {
            let x = f64::from(step) / 10.0;
            assert!((linear.ease(x) - x).abs() < 1e-4);
        }
    }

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
