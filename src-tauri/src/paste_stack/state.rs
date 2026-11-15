//! The Paste Stack queue itself: item ids in paste order, in memory only.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::Serialize;

/// Most items a stack holds; adding beyond it drops the extra ids.
pub const MAX_STACK_ITEMS: usize = 500;

/// How long the item just pasted from the stack may not join it again. Its writeback is normally
/// skipped by the writeback guard (2 s); this also covers a writeback the guard misses (a late
/// Windows bitmap read, a second change event), which would otherwise re-queue the item and paste
/// it twice.
const RECENT_PASTE_WINDOW: Duration = Duration::from_secs(5);

/// Whether a stack is running and which items it holds, front = next to paste.
#[derive(Debug, Default)]
pub struct PasteStack {
    active: bool,
    ids: VecDeque<String>,
    /// The item last pasted from the stack, and when.
    last_pasted: Option<(String, Instant)>,
}

/// What the panel and the shelf button need to know without loading the items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteStackStatus {
    pub active: bool,
    pub count: usize,
}

impl PasteStack {
    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn status(&self) -> PasteStackStatus {
        PasteStackStatus {
            active: self.active,
            count: self.ids.len(),
        }
    }

    pub fn ids(&self) -> Vec<String> {
        self.ids.iter().cloned().collect()
    }

    /// Starts a stack; an already running one keeps its items.
    pub fn start(&mut self) {
        self.active = true;
    }

    /// Ends the stack and forgets its items.
    pub fn stop(&mut self) {
        self.active = false;
        self.ids.clear();
        self.last_pasted = None;
    }

    /// Records the item `paste_next` just took, so its own writeback cannot re-queue it.
    pub fn mark_pasted(&mut self, id: &str, now: Instant) {
        self.last_pasted = Some((id.to_owned(), now));
    }

    /// A copy the watcher stored joins a running stack, unless it is the writeback of the item
    /// just pasted. Returns whether it was added.
    pub fn capture(&mut self, id: &str, now: Instant) -> bool {
        if !self.active {
            return false;
        }

        let just_pasted = self.last_pasted.as_ref().is_some_and(|(pasted, at)| {
            pasted == id && now.saturating_duration_since(*at) < RECENT_PASTE_WINDOW
        });
        if just_pasted {
            return false;
        }

        self.extend([id]) > 0
    }

    /// Appends ids in the order given. Ids already in the stack stay where they are, and the stack
    /// never grows past [`MAX_STACK_ITEMS`]. Returns how many were added.
    pub fn extend<I, S>(&mut self, ids: I) -> usize
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        // An ended stack stays empty: a late add must not reappear in the next stack.
        if !self.active {
            return 0;
        }

        let mut added = 0;
        for id in ids {
            if self.ids.len() >= MAX_STACK_ITEMS {
                break;
            }

            let id = id.into();
            if self.ids.contains(&id) {
                continue;
            }

            self.ids.push_back(id);
            added += 1;
        }

        added
    }

    /// Removes one id; returns whether it was there.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(index) = self.ids.iter().position(|current| current == id) else {
            return false;
        };
        self.ids.remove(index);

        true
    }

    /// Removes every id the predicate rejects (items deleted from the history).
    pub fn retain(&mut self, keep: impl FnMut(&String) -> bool) {
        self.ids.retain(keep);
    }

    /// Flips the paste order of the items left.
    pub fn reverse(&mut self) {
        self.ids.make_contiguous().reverse();
    }

    /// Empties the stack and keeps it running.
    pub fn clear(&mut self) {
        self.ids.clear();
    }

    /// Takes the next item to paste.
    pub fn pop_front(&mut self) -> Option<String> {
        self.ids.pop_front()
    }

    /// Puts an item back as the next one, after a paste that failed.
    pub fn push_front(&mut self, id: String) {
        if !self.active || self.ids.contains(&id) {
            return;
        }

        self.ids.push_front(id);
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stack_with(ids: &[&str]) -> PasteStack {
        let mut stack = PasteStack::default();
        stack.start();
        stack.extend(ids.iter().copied());
        stack
    }

    #[test]
    fn pastes_in_copy_order() {
        let mut stack = stack_with(&["a", "b", "c"]);

        assert_eq!(stack.pop_front().as_deref(), Some("a"));
        assert_eq!(stack.pop_front().as_deref(), Some("b"));
        assert_eq!(stack.pop_front().as_deref(), Some("c"));
        assert_eq!(stack.pop_front(), None);
    }

    #[test]
    fn adding_an_item_twice_keeps_its_place() {
        let mut stack = stack_with(&["a", "b"]);

        assert_eq!(stack.extend(["a", "c"]), 1);
        assert_eq!(stack.ids(), ["a", "b", "c"]);
    }

    #[test]
    fn reverse_flips_what_is_left_and_new_items_go_last() {
        let mut stack = stack_with(&["a", "b", "c"]);
        stack.pop_front();

        stack.reverse();
        stack.extend(["d"]);

        assert_eq!(stack.ids(), ["c", "b", "d"]);
    }

    #[test]
    fn remove_drops_only_that_item() {
        let mut stack = stack_with(&["a", "b", "c"]);

        assert!(stack.remove("b"));
        assert!(!stack.remove("x"));
        assert_eq!(stack.ids(), ["a", "c"]);
    }

    #[test]
    fn stop_forgets_items_and_clear_keeps_the_stack_running() {
        let mut stack = stack_with(&["a"]);

        stack.clear();
        assert!(stack.is_active());
        assert!(stack.is_empty());

        stack.extend(["b"]);
        stack.stop();
        assert!(!stack.is_active());
        assert!(stack.is_empty());
    }

    #[test]
    fn a_failed_paste_puts_the_item_back_first() {
        let mut stack = stack_with(&["a", "b"]);
        let next = stack.pop_front().unwrap();

        stack.push_front(next);

        assert_eq!(stack.ids(), ["a", "b"]);
    }

    #[test]
    fn the_writeback_of_the_item_just_pasted_does_not_rejoin() {
        let start = Instant::now();
        let mut stack = stack_with(&["a", "b"]);
        let pasted = stack.pop_front().unwrap();
        stack.mark_pasted(&pasted, start);

        assert!(!stack.capture("a", start + Duration::from_secs(1)));
        assert!(stack.capture("c", start + Duration::from_secs(1)));
        assert!(stack.capture("a", start + RECENT_PASTE_WINDOW));
        assert_eq!(stack.ids(), ["b", "c", "a"]);
    }

    #[test]
    fn copies_join_only_a_running_stack() {
        let mut stack = PasteStack::default();

        assert!(!stack.capture("a", Instant::now()));
        stack.start();
        assert!(stack.capture("a", Instant::now()));
    }

    #[test]
    fn an_ended_stack_takes_no_late_items() {
        let mut stack = stack_with(&["a"]);
        let next = stack.pop_front().unwrap();
        stack.stop();

        stack.push_front(next);
        assert_eq!(stack.extend(["b"]), 0);

        stack.start();
        assert!(stack.is_empty());
    }

    #[test]
    fn the_stack_stops_growing_at_the_cap() {
        let mut stack = PasteStack::default();
        stack.start();
        let ids: Vec<String> = (0..MAX_STACK_ITEMS + 5).map(|i| i.to_string()).collect();

        assert_eq!(stack.extend(ids), MAX_STACK_ITEMS);
        assert_eq!(stack.status().count, MAX_STACK_ITEMS);
    }
}
