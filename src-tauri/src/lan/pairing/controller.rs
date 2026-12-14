//! Coordinates the pairing window, user decisions and snapshots across commands and sockets.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::net::TcpStream;
use tokio::sync::{oneshot, watch};
use tokio::time::{sleep_until, Instant};
use tokio_rustls::StartHandshake;

use super::session::{Comparison, Outcome, UserDecision};
use super::window::{PairingSocket, PairingWindow, MAX_ATTEMPTS};
use crate::core::sync::LockExt;
use crate::lan::discovery::{PairingRoute, Routes};
use crate::lan::identity::DeviceId;
use crate::lan::wire::DeviceName;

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
    Paired {
        device_id: DeviceId,
        name: DeviceName,
    },
    Failed {
        reason: Failure,
        attempts_left: u8,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Failure {
    Mismatch,
    Interrupted,
    Limit,
    Expired,
    CancelledRemote,
    Rejected,
    Protocol,
}

impl PairingState {
    /// Converts the protocol's terminal result using the budget remaining on this device.
    fn finish(outcome: Outcome, spent: u8) -> Self {
        let attempts_left = MAX_ATTEMPTS.saturating_sub(spent);
        let reason = match outcome {
            Outcome::Paired(peer) => {
                return Self::Paired {
                    device_id: peer.device_id,
                    name: peer.name,
                }
            }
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

    fn expired() -> Self {
        Self::Failed {
            reason: Failure::Expired,
            attempts_left: 0,
        }
    }
}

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
    routes: Routes,
    deadline: Instant,
    expires_at: DateTime<Utc>,
    cancel: watch::Sender<bool>,
    peers_changed: watch::Sender<()>,
}

impl State {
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
        peers_changed: watch::Sender<()>,
        publish: Publish,
    ) -> PairingState {
        let mut state = self.0.lock_or_recover();
        if state.open.is_some() {
            return state.snapshot.clone();
        }

        let deadline = window.deadline();
        let expires_at = Utc::now() + deadline.saturating_duration_since(Instant::now());
        let open = Arc::new(OpenWindow {
            window: tokio::sync::Mutex::new(window),
            routes,
            deadline,
            expires_at,
            cancel: watch::channel(false).0,
            peers_changed,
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
                        if state.is_current(&open) && !state.busy {
                            state.close(PairingState::expired());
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
        self.run(open, socket, false).await;
    }

    /// Reserves before completing TLS. Additional pairing hellos are dropped without a response.
    pub(in crate::lan) async fn accept(&self, hello: StartHandshake<TcpStream>) {
        let open = {
            let mut state = self.0.lock_or_recover();
            let Some(open) = state.open.clone() else {
                return;
            };
            if state.busy || Instant::now() >= open.deadline {
                return;
            }
            state.busy = true;
            open
        };
        self.run(open, PairingSocket::Started(Box::new(hello)), true)
            .await;
    }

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
    async fn run(&self, open: Arc<OpenWindow>, socket: PairingSocket, inbound: bool) {
        let mut window = open.window.lock().await;
        let mut cancel = open.cancel.subscribe();
        let outcome = window
            .run(
                socket,
                |name| self.request(&open, name),
                |comparison, attempt| self.compare(&open, comparison, attempt),
                async {
                    let _ = cancel.wait_for(|closed| *closed).await;
                },
            )
            .await
            .unwrap_or(Outcome::Interrupted);

        let paired = matches!(outcome, Outcome::Paired(_));
        if paired {
            open.peers_changed.send_replace(());
        }
        let mut state = self.0.lock_or_recover();
        if !state.is_current(&open) {
            return;
        }

        let declined = inbound && matches!(outcome, Outcome::Rejected);
        let snapshot = if !paired && Instant::now() >= open.deadline {
            PairingState::expired()
        } else if declined {
            open.picker()
        } else {
            PairingState::finish(outcome, window.spent())
        };
        state.busy = false;
        state.decision = None;
        if paired
            || matches!(
                snapshot,
                PairingState::Closed
                    | PairingState::Failed {
                        reason: Failure::Expired | Failure::Limit,
                        ..
                    }
            )
        {
            state.close(snapshot);
        } else if !inbound
            || matches!(
                state.snapshot,
                PairingState::Request { .. }
                    | PairingState::Compare { .. }
                    | PairingState::WaitingConfirm { .. }
            )
        {
            state.set(snapshot);
        }
    }

    /// Pauses the responder before a nonce is released or an attempt charged.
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
        response.await.unwrap_or(false)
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
    use crate::lan::PeerRecord;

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
        let paired =
            PairingState::finish(Outcome::Paired(PeerRecord::paired(*key.spki(), name)), 1);
        assert!(
            matches!(paired, PairingState::Paired { device_id, .. } if &device_id == key.device_id())
        );
    }
}
