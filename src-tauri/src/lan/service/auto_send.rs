//! Keeps one in-flight and at most one pending local copy per opted-in peer.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{AppHandle, Manager};
use tokio::sync::watch;

use super::{DeviceId, LanService};
use crate::core::sync::LockExt;
use crate::db::items::UpsertResult;
use crate::db::models::ClipboardItem;
use crate::lan::delivery::client::outbound_plain_text;
use crate::lan::session::has_changed;
use crate::lan::SendResult;

#[derive(Default)]
pub(in crate::lan) struct AutoDispatch(Mutex<HashMap<DeviceId, Slot>>);

/// Per-peer queue state. Dropping the slot closes `worker`, which revokes its task.
struct Slot {
    /// Newest capture accepted for this peer. An older read that finishes later is ignored, so
    /// a slow clipboard read can never replace a newer copy.
    latest: Instant,
    pending: Option<Arc<CapturedText>>,
    worker: Option<watch::Sender<()>>,
}

/// A stored local copy: the hash pins the text that was captured, `source_device_id` is set
/// when the text matches a card received over LAN, so it is never sent back to that device.
struct CapturedText {
    id: String,
    text_hash: blake3::Hash,
    source_device_id: Option<String>,
    observed_at: Instant,
}

impl AutoDispatch {
    fn is_empty(&self) -> bool {
        self.0.lock_or_recover().is_empty()
    }

    /// Dropping removed slots revokes their workers, including active sends.
    pub(in crate::lan) fn retain_devices(&self, devices: HashSet<DeviceId>) {
        let mut slots = self.0.lock_or_recover();
        slots.retain(|id, _| devices.contains(id));
        let now = Instant::now();
        for id in devices {
            slots.entry(id).or_insert(Slot {
                latest: now,
                pending: None,
                worker: None,
            });
        }
    }

    /// Queues only eligible copies and returns a worker token for each idle recipient.
    fn enqueue(&self, capture: CapturedText) -> Vec<(DeviceId, watch::Receiver<()>)> {
        let mut slots = self.0.lock_or_recover();
        if slots.is_empty() {
            return Vec::new();
        }
        let capture = Arc::new(capture);
        let mut start = Vec::new();
        for (id, slot) in slots.iter_mut() {
            if capture.observed_at < slot.latest
                || capture.source_device_id.as_deref() == Some(id.as_str())
            {
                continue;
            }
            slot.latest = capture.observed_at;
            slot.pending = Some(capture.clone());
            if slot.worker.is_none() {
                let (owner, worker) = watch::channel(());
                slot.worker = Some(owner);
                start.push((id.clone(), worker));
            }
        }
        start
    }

    /// An expired worker cannot consume a new opt-in's copy. After an `offline` result the
    /// pending copy is dropped too, even if it arrived during that send: nothing is queued for
    /// a peer that is away.
    fn next(
        &self,
        id: &DeviceId,
        worker: &watch::Receiver<()>,
        offline: bool,
    ) -> Option<Arc<CapturedText>> {
        let mut slots = self.0.lock_or_recover();
        let slot = slots.get_mut(id)?;
        if has_changed(worker) {
            return None;
        }
        let pending = slot.pending.take();
        if offline || pending.is_none() {
            slot.worker = None;
            return None;
        }
        pending
    }

    /// A concurrent manual send keeps the lane. Preserve the copy only if it is still the latest.
    fn defer(&self, id: &DeviceId, worker: &watch::Receiver<()>, copy: Arc<CapturedText>) {
        let mut slots = self.0.lock_or_recover();
        if let Some(slot) = slots.get_mut(id) {
            if !has_changed(worker) && slot.pending.is_none() {
                slot.pending = Some(copy);
            }
        }
    }

    /// Frees the slot for a new worker if `worker` still owns it; a revoked token is a no-op.
    fn release(&self, id: &DeviceId, worker: &watch::Receiver<()>) {
        let mut slots = self.0.lock_or_recover();
        if let Some(slot) = slots.get_mut(id) {
            if slot
                .worker
                .as_ref()
                .is_some_and(|owner| owner.subscribe().same_channel(worker))
            {
                slot.worker = None;
            }
        }
    }
}

/// Releases the peer's slot however the worker ends, including a panic in the send path, so
/// later captures can start a new worker.
struct WorkerGuard<'a> {
    dispatch: &'a AutoDispatch,
    device_id: DeviceId,
    worker: watch::Receiver<()>,
}

impl Drop for WorkerGuard<'_> {
    fn drop(&mut self) {
        self.dispatch.release(&self.device_id, &self.worker);
    }
}

/// Called only after the watcher successfully persists a live local copy.
pub(crate) fn on_captured(
    app: &AppHandle,
    result: UpsertResult,
    item: ClipboardItem,
    observed_at: Instant,
) {
    let Some(service) = app.try_state::<LanService>() else {
        return;
    };
    let dispatch = &service.0.auto_dispatch;
    if dispatch.is_empty() {
        return;
    }
    let Some(plain) = outbound_plain_text(&item) else {
        return;
    };
    let capture = CapturedText {
        id: result.id,
        text_hash: blake3::hash(plain.as_bytes()),
        source_device_id: result.source_device_id,
        observed_at,
    };
    for (device_id, worker) in dispatch.enqueue(capture) {
        tauri::async_runtime::spawn(run_peer(service.inner().clone(), device_id, worker));
    }
}

/// Shares the manual send lane and its delivery checks, with cancellation specific to auto-send.
async fn run_peer(service: LanService, device_id: DeviceId, mut worker: watch::Receiver<()>) {
    let dispatch = &service.0.auto_dispatch;
    let _guard = WorkerGuard {
        dispatch,
        device_id: device_id.clone(),
        worker: worker.clone(),
    };
    let mut lane_released = service.0.send_lane_released.subscribe();
    let mut offline = false;
    while let Some(copy) = dispatch.next(&device_id, &worker, offline) {
        lane_released.borrow_and_update();
        let outcome = tokio::select! {
            biased;
            _ = worker.changed() => Ok(SendResult::Cancelled),
            result = service.send_card(&copy.id, &device_id, Some(copy.text_hash)) => result,
        };
        let Ok(outcome) = outcome else {
            dispatch.defer(&device_id, &worker, copy);
            tokio::select! {
                _ = worker.changed() => break,
                _ = lane_released.changed() => continue,
            }
        };
        log::debug!(
            "LAN auto-send peer={} outcome={outcome:?}",
            device_id.short()
        );
        offline = outcome == SendResult::Offline && !service.peer_is_online(&device_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn id(digit: char) -> DeviceId {
        DeviceId::try_from(digit.to_string().repeat(64)).unwrap()
    }

    fn capture(id: &str, observed_at: Instant, source: Option<&DeviceId>) -> CapturedText {
        CapturedText {
            id: id.into(),
            text_hash: blake3::hash(b"synthetic text"),
            source_device_id: source.map(|device| device.as_str().to_owned()),
            observed_at,
        }
    }

    #[test]
    fn captures_outside_the_opt_in_are_ignored_and_revocation_drops_the_worker() {
        let dispatch = AutoDispatch::default();
        let peer = id('a');
        let before = Instant::now() - Duration::from_secs(1);
        assert!(dispatch.enqueue(capture("off", before, None)).is_empty());

        dispatch.retain_devices(HashSet::from([peer.clone()]));
        assert!(dispatch.enqueue(capture("old", before, None)).is_empty());
        let mut jobs = dispatch.enqueue(capture("on", Instant::now(), None));
        let (_, worker) = jobs.pop().unwrap();

        dispatch.retain_devices(HashSet::new());
        dispatch.retain_devices(HashSet::from([peer.clone()]));
        let mut jobs = dispatch.enqueue(capture("new", Instant::now(), None));
        let (_, replacement) = jobs.pop().unwrap();
        assert!(dispatch.next(&peer, &worker, false).is_none());
        assert_eq!(dispatch.next(&peer, &replacement, false).unwrap().id, "new");
    }

    #[test]
    fn only_the_latest_pending_copy_runs_and_local_dedup_can_send_again() {
        let dispatch = AutoDispatch::default();
        let peer = id('a');
        dispatch.retain_devices(HashSet::from([peer.clone()]));
        let t = Instant::now();
        let (_, worker) = dispatch.enqueue(capture("first", t, None)).pop().unwrap();
        assert_eq!(dispatch.next(&peer, &worker, false).unwrap().id, "first");

        assert!(dispatch.enqueue(capture("other", t, None)).is_empty());
        assert!(dispatch
            .enqueue(capture("first", t + Duration::from_millis(2), None))
            .is_empty());
        assert!(dispatch
            .enqueue(capture("late-old-read", t + Duration::from_millis(1), None))
            .is_empty());
        assert_eq!(dispatch.next(&peer, &worker, false).unwrap().id, "first");
        assert!(dispatch.next(&peer, &worker, false).is_none());
    }

    #[test]
    fn a_manual_send_keeps_only_the_newest_copy_waiting_for_the_lane() {
        let dispatch = AutoDispatch::default();
        let peer = id('a');
        dispatch.retain_devices(HashSet::from([peer.clone()]));
        let now = Instant::now();
        let (_, worker) = dispatch.enqueue(capture("first", now, None)).pop().unwrap();
        let busy = dispatch.next(&peer, &worker, false).unwrap();
        dispatch.enqueue(capture("second", now + Duration::from_millis(1), None));
        dispatch.defer(&peer, &worker, busy);
        assert_eq!(dispatch.next(&peer, &worker, false).unwrap().id, "second");
    }

    #[test]
    fn a_recopy_skips_its_source_and_an_offline_send_drops_pending_work() {
        let dispatch = AutoDispatch::default();
        let source = id('a');
        let other = id('b');
        dispatch.retain_devices(HashSet::from([source.clone(), other.clone()]));
        let now = Instant::now();
        let mut jobs = dispatch.enqueue(capture("received", now, Some(&source)));
        assert_eq!(jobs.len(), 1);
        let (target, worker) = jobs.pop().unwrap();
        assert_eq!(target, other);
        assert!(dispatch.next(&other, &worker, false).is_some());
        assert!(dispatch
            .enqueue(capture("pending", now, Some(&source)))
            .is_empty());
        assert!(dispatch.next(&other, &worker, true).is_none());
        assert!(has_changed(&worker));
    }

    #[test]
    fn an_ended_worker_frees_its_slot_but_a_revoked_one_cannot_free_a_newer_worker() {
        let dispatch = AutoDispatch::default();
        let peer = id('a');
        dispatch.retain_devices(HashSet::from([peer.clone()]));
        let now = Instant::now();
        let (_, crashed) = dispatch.enqueue(capture("first", now, None)).pop().unwrap();
        assert!(dispatch
            .enqueue(capture("second", now + Duration::from_millis(1), None))
            .is_empty());

        dispatch.release(&peer, &crashed);
        let (_, revoked) = dispatch
            .enqueue(capture("third", now + Duration::from_millis(2), None))
            .pop()
            .unwrap();

        dispatch.retain_devices(HashSet::new());
        dispatch.retain_devices(HashSet::from([peer.clone()]));
        let (_, current) = dispatch
            .enqueue(capture("fourth", Instant::now(), None))
            .pop()
            .unwrap();
        dispatch.release(&peer, &revoked);
        assert!(dispatch
            .enqueue(capture("fifth", Instant::now(), None))
            .is_empty());
        assert_eq!(dispatch.next(&peer, &current, false).unwrap().id, "fifth");
    }
}
