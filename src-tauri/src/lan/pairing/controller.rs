//! Coordinates the pairing window, user decisions and snapshots across commands and sockets.

use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, watch};
use tokio::time::{sleep_until, timeout, Instant};
use tokio_rustls::StartHandshake;

use super::inbound::{self, Faults};
use super::session::{Comparison, Outcome, UserDecision};
use super::tls::PairingTls;
use super::window::{PairingSocket, PairingWindow, MAX_ATTEMPTS};
use crate::core::sync::LockExt;
use crate::lan::admission::Entry;
use crate::lan::delivery::DeliveryEndpoint;
use crate::lan::discovery::{PairingRoute, Routes};
use crate::lan::identity::DeviceId;
use crate::lan::wire::DeviceName;
use crate::lan::PeerRecord;

use super::reach;

/// An unauthenticated DNS-SD label. Only comparison names are bound to the code.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub(crate) struct PairingCandidate {
    pub(in crate::lan) id: String,
    pub(in crate::lan) name: DeviceName,
    pub(in crate::lan) known: bool,
}

/// The latest pairing state, shared by the event and the snapshot command.
#[derive(Clone, Serialize, Default)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum PairingState {
    #[default]
    Closed,
    Open {
        candidates: Vec<PairingCandidate>,
        expires_at: DateTime<Utc>,
    },
    WaitingAccept {
        name: DeviceName,
    },
    Request {
        name: DeviceName,
    },
    Compare {
        code: String,
        peer_name: DeviceName,
        attempt: u8,
        max_attempts: u8,
    },
    WaitingConfirm {
        peer_name: DeviceName,
    },
    Checking,
    Paired {
        device_id: DeviceId,
        name: DeviceName,
        can_send: bool,
        can_receive: Option<bool>,
    },
    Failed {
        reason: Failure,
        attempts_left: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
/// Why the last attempt ended. A rejection before comparison is distinct from a
/// remote rejection after comparison begins.
pub(crate) enum Failure {
    Mismatch,
    Interrupted,
    Limit,
    Expired,
    /// The peer rejected during comparison or cancelled an incoming request.
    CancelledRemote,
    /// The responder declined before releasing its nonce.
    Rejected,
    Protocol,
}

impl PairingState {
    /// Converts the protocol's terminal result using the budget remaining on this device.
    fn finish(outcome: Outcome, spent: u8) -> Self {
        let attempts_left = MAX_ATTEMPTS.saturating_sub(spent);
        let reason = match outcome {
            // A saved pairing without a retained connection has no reachability report.
            Outcome::Paired(peer) => return Self::paired(peer, false, None),
            Outcome::Closed => return Self::Closed,
            Outcome::TimedOut => return Self::expired(),
            _ if attempts_left == 0 => Failure::Limit,
            Outcome::Mismatch => Failure::Mismatch,
            Outcome::Interrupted => Failure::Interrupted,
            Outcome::CancelledRemote => Failure::CancelledRemote,
            Outcome::Rejected => Failure::Rejected,
            Outcome::ProtocolError => Failure::Protocol,
        };
        Self::Failed {
            reason,
            attempts_left,
        }
    }

    fn paired(peer: PeerRecord, can_send: bool, can_receive: Option<bool>) -> Self {
        Self::Paired {
            device_id: peer.device_id,
            name: peer.name,
            can_send,
            can_receive,
        }
    }

    fn expired() -> Self {
        Self::Failed {
            reason: Failure::Expired,
            attempts_left: 0,
        }
    }
}

/// Time to answer an incoming request. Until then no other device can ask.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(30);

type Publish = Box<dyn Fn(&PairingState) + Send + Sync>;

enum Decision {
    Accept(oneshot::Sender<bool>),
    Compare(oneshot::Sender<UserDecision>, DeviceName),
}

/// One controller per listener lifecycle. The short synchronous lock orders snapshots and
/// admissions. The async window lock lets lifecycle changes wait for any trust write to finish.
#[derive(Clone, Default)]
pub(in crate::lan) struct Pairing(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    snapshot: PairingState,
    publish: Option<Publish>,
    open: Option<Arc<OpenWindow>>,
    busy: bool,
    decision: Option<Decision>,
}

struct OpenWindow {
    window: tokio::sync::Mutex<PairingWindow>,
    inbound_tls: Arc<PairingTls>,
    faults: Faults,
    routes: Routes,
    deadline: Instant,
    expires_at: DateTime<Utc>,
    cancel: watch::Sender<bool>,
    endpoint: Arc<DeliveryEndpoint>,
    port: u16,
}

impl State {
    /// Stores and publishes one transition under the controller lock.
    fn set(&mut self, snapshot: PairingState) {
        self.snapshot = snapshot;
        if let Some(publish) = &self.publish {
            publish(&self.snapshot);
        }
    }

    /// Withdraws the name at the same transition that revokes admission.
    fn close(&mut self, snapshot: PairingState) -> Option<Arc<OpenWindow>> {
        let open = self.open.take();
        if let Some(open) = &open {
            open.cancel.send_replace(true);
            open.routes.advertise_pairing(None);
        }
        self.decision = None;
        self.busy = false;
        if !matches!(
            (&self.snapshot, &snapshot),
            (PairingState::Closed, PairingState::Closed)
        ) {
            self.set(snapshot);
        }
        if matches!(self.snapshot, PairingState::Closed) {
            self.publish = None;
        }
        open
    }

    /// Releases the active lane and publishes only results relevant to the user.
    fn finish_attempt(&mut self, snapshot: PairingState, inbound: bool) {
        self.busy = false;
        self.decision = None;
        if matches!(
            snapshot,
            PairingState::Closed
                | PairingState::Paired { .. }
                | PairingState::Failed {
                    reason: Failure::Expired | Failure::Limit,
                    ..
                }
        ) {
            self.close(snapshot);
        } else if !inbound
            || matches!(
                self.snapshot,
                PairingState::Request { .. }
                    | PairingState::Compare { .. }
                    | PairingState::WaitingConfirm { .. }
            )
        {
            self.set(snapshot);
        }
    }

    /// Whether an incoming request may take the lane of this window.
    fn lane_is_free(&self, open: &OpenWindow) -> bool {
        self.is_current(open) && !self.busy && Instant::now() < open.deadline
    }

    /// Guards against results arriving after cancellation or replacement.
    fn is_current(&self, open: &OpenWindow) -> bool {
        self.open
            .as_deref()
            .is_some_and(|current| std::ptr::eq(current, open))
    }
}

impl Pairing {
    pub(in crate::lan) fn snapshot(&self) -> PairingState {
        self.0.lock_or_recover().snapshot.clone()
    }

    /// Includes retryable failures that still have an open pairing window.
    #[cfg(target_os = "macos")]
    pub(in crate::lan) fn has_open_window(&self) -> bool {
        self.0.lock_or_recover().open.is_some()
    }

    /// Reopens the picker after a retryable result without allocating a fresh attempt budget.
    pub(in crate::lan) fn retry_picker(&self) -> Option<PairingState> {
        let mut state = self.0.lock_or_recover();
        let open = state.open.clone()?;
        if Instant::now() >= open.deadline {
            if !state.busy {
                state.close(PairingState::expired());
            }
        } else if matches!(state.snapshot, PairingState::Failed { .. }) {
            state.set(open.picker());
        }
        Some(state.snapshot.clone())
    }

    /// Publishes an open window and arms expiry even when no socket is active.
    pub(in crate::lan) fn open(
        &self,
        window: PairingWindow,
        routes: Routes,
        name: DeviceName,
        endpoint: Arc<DeliveryEndpoint>,
        port: u16,
        publish: Publish,
    ) -> PairingState {
        let mut state = self.0.lock_or_recover();
        if state.open.is_some() {
            return state.snapshot.clone();
        }
        let Some(inbound_tls) = window.tls() else {
            return state.snapshot.clone();
        };

        let deadline = window.deadline();
        let expires_at = Utc::now() + deadline.saturating_duration_since(Instant::now());
        let open = Arc::new(OpenWindow {
            window: tokio::sync::Mutex::new(window),
            inbound_tls,
            faults: Faults::default(),
            routes,
            deadline,
            expires_at,
            cancel: watch::channel(false).0,
            endpoint,
            port,
        });
        state.publish = Some(publish);
        state.open = Some(open.clone());
        open.routes.advertise_pairing(Some(name));
        state.set(open.picker());

        let pairing = Arc::downgrade(&self.0);
        let mut cancel = open.cancel.subscribe();
        tokio::spawn(async move {
            tokio::select! {
                _ = cancel.wait_for(|closed| *closed) => {}
                _ = sleep_until(deadline) => {
                    if let Some(pairing) = pairing.upgrade() {
                        let mut state = pairing.lock_or_recover();
                        if state.is_current(&open) {
                            if !state.busy {
                                state.close(PairingState::expired());
                            } else if matches!(state.snapshot, PairingState::Checking) {
                                open.routes.advertise_pairing(None);
                            }
                        }
                    }
                }
            }
        });

        state.snapshot.clone()
    }

    /// Closes admission and waits for any in-progress trust write before the next lifecycle edit.
    pub(in crate::lan) async fn cancel(&self) -> PairingState {
        let open = {
            let mut state = self.0.lock_or_recover();
            state.close(PairingState::Closed)
        };
        if let Some(open) = open {
            let _finished = open.window.lock().await;
        }
        self.snapshot()
    }

    /// Refreshes the open picker when discovery changes and suppresses duplicate events.
    pub(in crate::lan) fn refresh_picker(&self) {
        let mut state = self.0.lock_or_recover();
        let (Some(open), PairingState::Open { candidates, .. }) = (&state.open, &state.snapshot)
        else {
            return;
        };
        let latest = open.routes.picker();
        if *candidates != latest {
            let expires_at = open.expires_at;
            state.set(PairingState::Open {
                candidates: latest,
                expires_at,
            });
        }
    }

    /// Reserves the single socket lane and starts an outbound attempt independently of invoke.
    pub(in crate::lan) fn pair_with(&self, id: &str) -> PairingState {
        let mut state = self.0.lock_or_recover();
        let Some(open) = state.open.clone() else {
            return state.snapshot.clone();
        };
        if state.busy || Instant::now() >= open.deadline {
            return state.snapshot.clone();
        }
        let Some(candidate) = open.routes.pairing_route(id) else {
            state.set(open.picker());
            return state.snapshot.clone();
        };

        state.busy = true;
        state.set(PairingState::WaitingAccept {
            name: candidate.summary.name.clone(),
        });
        let pairing = self.clone();
        tokio::spawn(async move {
            pairing.connect(open, candidate).await;
        });
        state.snapshot.clone()
    }

    async fn connect(&self, open: Arc<OpenWindow>, candidate: PairingRoute) {
        let socket = PairingSocket::Discover(candidate, open.routes.clone());
        self.run(open, socket, None).await;
    }

    /// Takes the single lane only for a complete request. Others are dropped without a response.
    pub(in crate::lan) async fn accept(&self, hello: StartHandshake<TcpStream>, entry: Entry) {
        let open = {
            let state = self.0.lock_or_recover();
            match &state.open {
                Some(open) if state.lane_is_free(open) => open.clone(),
                _ => return,
            }
        };
        let source = entry.source();
        if open.faults.ignores(source) {
            log::debug!("LAN dropped a pairing request from an ignored source");
            return;
        }

        let mut cancel = open.cancel.subscribe();
        let request = tokio::select! {
            biased;
            _ = cancel.wait_for(|closed| *closed) => return,
            _ = sleep_until(open.deadline) => return,
            request = inbound::receive(&open.inbound_tls, hello, entry) => request,
        };
        let request = match request {
            Ok(request) => request,
            Err(error) => {
                log::debug!("LAN pairing request incomplete: {:?}", error.kind());
                open.faults.add(source);
                return;
            }
        };

        {
            let mut state = self.0.lock_or_recover();
            if !state.lane_is_free(&open) {
                return;
            }
            state.busy = true;
        }
        let socket = PairingSocket::Requested(Box::new(request));
        self.run(open, socket, Some(source)).await;
    }

    /// Resolves the current incoming request exactly once.
    pub(in crate::lan) fn answer(&self, accept: bool) -> PairingState {
        let mut state = self.0.lock_or_recover();
        match state.decision.take() {
            Some(Decision::Accept(answer)) => {
                let _ = answer.send(accept);
            }
            other => state.decision = other,
        }
        state.snapshot.clone()
    }

    /// Resolves comparison once and hides the code while waiting for the peer.
    pub(in crate::lan) fn confirm(&self, matches: bool) -> PairingState {
        let mut state = self.0.lock_or_recover();
        match state.decision.take() {
            Some(Decision::Compare(answer, peer_name)) => {
                let decision = if matches {
                    UserDecision::Confirmed
                } else {
                    UserDecision::Rejected
                };
                if answer.send(decision).is_ok() && matches {
                    state.set(PairingState::WaitingConfirm { peer_name });
                }
            }
            other => state.decision = other,
        }
        state.snapshot.clone()
    }

    /// Runs one admitted exchange. Stale tasks cannot publish to subsequent windows.
    /// Only an incoming one has a source.
    async fn run(&self, open: Arc<OpenWindow>, socket: PairingSocket, source: Option<IpAddr>) {
        let inbound = source.is_some();
        let mut window = open.window.lock().await;
        let spent_before = window.spent();
        let mut cancel = open.cancel.subscribe();
        let (outcome, connection) = window
            .run(
                socket,
                |name| self.request(&open, name),
                |comparison, attempt| self.compare(&open, comparison, attempt),
                async {
                    let _ = cancel.wait_for(|closed| *closed).await;
                },
            )
            .await
            .unwrap_or((Outcome::Interrupted, None));

        let outcome = match (outcome, connection) {
            (Outcome::Paired(peer), Some(connection)) => {
                self.check(&open, peer, connection, inbound).await;
                return;
            }
            (outcome, _) => outcome,
        };
        let mut state = self.0.lock_or_recover();
        if !state.is_current(&open) {
            return;
        }

        let spent = window.spent();
        if let Some(source) = source.filter(|_| spent_before == spent) {
            match outcome {
                Outcome::Rejected => open.faults.ignore(source),
                _ => open.faults.add(source),
            }
        }
        let snapshot = attempt_snapshot(
            outcome,
            spent,
            inbound,
            Instant::now() >= open.deadline,
            || open.picker(),
        );
        state.finish_attempt(snapshot, inbound);
    }

    /// Publishes the check only for the current attempt and lets cancellation drop its sockets.
    async fn check(
        &self,
        open: &OpenWindow,
        peer: PeerRecord,
        connection: super::tls::PairingConnection,
        inbound: bool,
    ) {
        {
            let mut state = self.0.lock_or_recover();
            if !state.is_current(open) {
                return;
            }
            if Instant::now() >= open.deadline {
                open.routes.advertise_pairing(None);
            }
            state.set(PairingState::Checking);
        }

        let mut cancel = open.cancel.subscribe();
        let (can_send, can_receive) = tokio::select! {
            biased;
            _ = cancel.wait_for(|closed| *closed) => return,
            result = reach::exchange(&open.endpoint, &open.routes, &peer, connection, inbound, open.port) => result,
        };
        let mut state = self.0.lock_or_recover();
        if state.is_current(open) {
            state.finish_attempt(PairingState::paired(peer, can_send, can_receive), inbound);
        }
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(in crate::lan) async fn pause_before_save(&self) -> oneshot::Sender<()> {
        let open = self.0.lock_or_recover().open.clone().unwrap();
        let (resume, paused) = oneshot::channel();
        open.window.lock().await.before_save = Some(paused);
        resume
    }

    /// Pauses the responder before a nonce is released or an attempt charged. No answer in time
    /// counts as a refusal, so a stranger's request cannot hold the lane for long.
    async fn request(&self, open: &OpenWindow, name: DeviceName) -> bool {
        let (answer, response) = oneshot::channel();
        {
            let mut state = self.0.lock_or_recover();
            if !state.is_current(open) {
                return false;
            }
            state.decision = Some(Decision::Accept(answer));
            state.set(PairingState::Request { name });
        }
        matches!(timeout(PROMPT_TIMEOUT, response).await, Ok(Ok(true)))
    }

    /// Publishes the code only via the pairing snapshot and waits for local confirmation.
    async fn compare(
        &self,
        open: &OpenWindow,
        comparison: Comparison,
        attempt: u8,
    ) -> Option<UserDecision> {
        let (answer, response) = oneshot::channel();
        {
            let mut state = self.0.lock_or_recover();
            if !state.is_current(open) {
                return None;
            }
            let Comparison { code, peer_name } = comparison;
            state.decision = Some(Decision::Compare(answer, peer_name.clone()));
            state.set(PairingState::Compare {
                code,
                peer_name,
                attempt,
                max_attempts: MAX_ATTEMPTS,
            });
        }
        response.await.ok()
    }
}

/// Chooses the visible result independently of state publication and socket admission.
fn attempt_snapshot(
    outcome: Outcome,
    spent: u8,
    inbound: bool,
    expired: bool,
    picker: impl FnOnce() -> PairingState,
) -> PairingState {
    if matches!(outcome, Outcome::Paired(_)) {
        return PairingState::finish(outcome, spent);
    }
    if expired {
        return PairingState::expired();
    }
    if inbound && matches!(outcome, Outcome::Rejected) {
        return picker();
    }
    PairingState::finish(outcome, spent)
}

impl OpenWindow {
    fn picker(&self) -> PairingState {
        PairingState::Open {
            candidates: self.routes.picker(),
            expires_at: self.expires_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::tls::tests::identity;

    #[test]
    fn unaccepted_requests_keep_the_window_open_without_spending_sas_attempts() {
        let picker = || PairingState::Open {
            candidates: Vec::new(),
            expires_at: Utc::now(),
        };
        assert!(matches!(
            attempt_snapshot(Outcome::Rejected, 0, true, false, picker),
            PairingState::Open { .. }
        ));
        assert!(matches!(
            attempt_snapshot(Outcome::Interrupted, 0, true, false, picker),
            PairingState::Failed {
                reason: Failure::Interrupted,
                attempts_left: 3
            }
        ));
        assert!(matches!(
            attempt_snapshot(Outcome::Interrupted, 0, true, true, picker),
            PairingState::Failed {
                reason: Failure::Expired,
                ..
            }
        ));
    }

    #[test]
    fn terminal_snapshot_maps_every_pairing_outcome() {
        for (outcome, reason, left) in [
            (Outcome::Mismatch, "mismatch", 2),
            (Outcome::Interrupted, "interrupted", 2),
            (Outcome::CancelledRemote, "cancelledRemote", 2),
            (Outcome::Rejected, "rejected", 2),
            (Outcome::ProtocolError, "protocol", 2),
            (Outcome::TimedOut, "expired", 0),
        ] {
            let value = serde_json::to_value(PairingState::finish(outcome, 1)).unwrap();
            assert_eq!(
                value,
                serde_json::json!({"state": "failed", "reason": reason, "attemptsLeft": left})
            );
        }

        let limit =
            serde_json::to_value(PairingState::finish(Outcome::Mismatch, MAX_ATTEMPTS)).unwrap();
        assert_eq!(
            limit,
            serde_json::json!({"state": "failed", "reason": "limit", "attemptsLeft": 0})
        );
        assert_eq!(
            serde_json::to_value(PairingState::finish(Outcome::Closed, 0)).unwrap(),
            serde_json::json!({"state": "closed"})
        );

        let key = identity().unwrap();
        let name = DeviceName::try_from("Synthetic peer".to_owned()).unwrap();
        let paired = serde_json::to_value(PairingState::Paired {
            device_id: key.device_id().clone(),
            name,
            can_send: false,
            can_receive: None,
        })
        .unwrap();
        assert_eq!(paired["state"], "paired");
        assert_eq!(paired["canSend"], false);
        assert!(paired
            .get("canReceive")
            .is_some_and(serde_json::Value::is_null));
        assert_eq!(
            serde_json::to_value(PairingState::Checking).unwrap()["state"],
            "checking"
        );
    }
}
