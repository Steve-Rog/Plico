//! Writeback loop suppression.
//!
//! When the app writes to the clipboard, the OS watcher fires and the write would be stored as a
//! new copy: a loop. Before writing, [`WritebackGuard::suppress`] records the `content_hash` of
//! what is written; the watcher calls [`WritebackGuard::should_skip`] and skips a match.
//!
//! It compares `content_hash` instead of a plain flag, so a real copy that arrives before the
//! writeback event is not swallowed. Entries also expire: if the written content equals what is
//! already on the clipboard (the OS may send no change event), the fingerprint does not stay and
//! swallow a later copy of the same content. HTML/RTF writebacks also write a plain-text fallback,
//! so the guard can hold several fingerprints for a short time.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a recorded writeback fingerprint stays valid. The watcher event usually arrives
/// within milliseconds; this leaves room without swallowing a later real copy.
const SUPPRESS_TTL: Duration = Duration::from_secs(2);

pub struct WritebackGuard {
    pending: Mutex<Vec<Pending>>,
}

struct Pending {
    content_hash: String,
    at: Instant,
}

impl Default for WritebackGuard {
    fn default() -> Self {
        Self {
            pending: Mutex::new(Vec::new()),
        }
    }
}

impl WritebackGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the `content_hash` of what is about to be written to the clipboard.
    pub fn suppress(&self, content_hash: String) {
        let mut pending = self.pending.lock().expect("writeback guard poisoned");
        pending.retain(|p| p.at.elapsed() <= SUPPRESS_TTL);
        pending.push(Pending {
            content_hash,
            at: Instant::now(),
        });
    }

    /// Whether this clipboard change was our own writeback: on a matching, unexpired fingerprint
    /// it returns `true` and consumes it; otherwise `false`. Expired entries are dropped.
    pub fn should_skip(&self, content_hash: &str) -> bool {
        let mut pending = self.pending.lock().expect("writeback guard poisoned");
        pending.retain(|p| p.at.elapsed() <= SUPPRESS_TTL);

        let Some(index) = pending.iter().position(|p| p.content_hash == content_hash) else {
            return false;
        };
        pending.remove(index);

        true
    }

    /// Takes active fingerprints along with a raw image before decoding can outlive the TTL.
    pub(super) fn pending_fingerprints(&self) -> Vec<String> {
        self.pending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .filter(|entry| entry.at.elapsed() <= SUPPRESS_TTL)
            .map(|entry| entry.content_hash.clone())
            .collect()
    }

    /// Test helper: inserts an already expired entry.
    #[cfg(test)]
    fn suppress_expired_for_test(&self, content_hash: String) {
        let mut pending = self.pending.lock().expect("writeback guard poisoned");
        pending.push(Pending {
            content_hash,
            at: Instant::now() - SUPPRESS_TTL - Duration::from_millis(1),
        });
    }

    /// Test helper: the number of recorded entries.
    #[cfg(test)]
    fn pending_len_for_test(&self) -> usize {
        let pending = self.pending.lock().expect("writeback guard poisoned");

        pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_once_then_resets() {
        let guard = WritebackGuard::new();
        guard.suppress("hash-a".to_owned());

        assert!(guard.should_skip("hash-a"));
        // The entry is consumed: the next (real) copy of the same content is not swallowed.
        assert!(!guard.should_skip("hash-a"));
    }

    #[test]
    fn supports_multiple_pending_hashes() {
        let guard = WritebackGuard::new();
        guard.suppress("hash-a".to_owned());
        guard.suppress("hash-b".to_owned());

        assert!(guard.should_skip("hash-a"));
        assert!(guard.should_skip("hash-b"));
        assert_eq!(guard.pending_len_for_test(), 0);
    }

    #[test]
    fn does_not_skip_unrelated_content() {
        let guard = WritebackGuard::new();
        guard.suppress("hash-a".to_owned());

        // A different real copy arrives before the writeback event → not swallowed, entry stays.
        assert!(!guard.should_skip("hash-b"));
        assert!(guard.should_skip("hash-a"));
    }

    #[test]
    fn snapshot_keeps_a_queued_images_writeback_fingerprint_after_expiry() {
        let guard = WritebackGuard::new();
        guard.suppress_expired_for_test("already-expired".to_owned());
        guard.suppress("queued-image".to_owned());

        let at_capture = guard.pending_fingerprints();
        for entry in guard.pending.lock().unwrap().iter_mut() {
            entry.at = Instant::now() - SUPPRESS_TTL - Duration::from_millis(1);
        }

        assert!(!guard.should_skip("queued-image"));
        assert_eq!(at_capture, ["queued-image"]);
    }

    #[test]
    fn expired_suppression_is_ignored() {
        let guard = WritebackGuard::new();
        guard.suppress_expired_for_test("hash-a".to_owned());

        assert!(!guard.should_skip("hash-a"));
    }
}
