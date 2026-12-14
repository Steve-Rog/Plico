use super::*;
use crate::lan::wire::DeviceName;
use crate::lan::PairingState;

struct PairDevice {
    _dir: tempfile::TempDir,
    service: LanService,
    memory: Memory,
    id: DeviceId,
    address: SocketAddr,
    name: DeviceName,
}

impl PairDevice {
    async fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let db = DatabaseState::new(memory_pool().await);
        let keys = MemoryKeyStore::default();
        let id = DeviceIdentity::load_or_create(&keys)
            .unwrap()
            .device_id()
            .clone();
        let memory = Memory::default();
        let service = test_service(loopback_only, memory.factory());
        let mut lifecycle = load(dir.path(), &service, db, &keys);
        lifecycle.name = name.to_owned();
        service.finish_initialization(lifecycle, |_| {}).await;
        change(&service, LanChange::Enabled(true)).await.unwrap();
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port(&service).await));
        eventually(|| memory.announcement().is_some()).await;
        Self {
            _dir: dir,
            service,
            memory,
            id,
            address,
            name: DeviceName::try_from(name.to_owned()).unwrap(),
        }
    }

    async fn open(&self) -> PairingState {
        let inner = &self.service.0;
        inner
            .lifecycle
            .lock()
            .await
            .open_pairing(&inner.suspension, inner.paired.clone(), |_| {})
            .unwrap()
    }

    async fn find(&self, peer: &Self) -> String {
        let (id, _) = peer.memory.announcement().unwrap();
        self.memory
            .resolve_pairing(&id, peer.address, Some(peer.name.clone()));
        let service = &self.service;
        timeout(TEST_WAIT, async {
            loop {
                service.0.lifecycle.lock().await.pairing.refresh_picker();
                if let PairingState::Open { candidates, .. } = service.pair_state() {
                    if candidates.iter().any(|candidate| candidate.id == id) {
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        id
    }

    async fn wait(&self, predicate: impl Fn(&PairingState) -> bool) -> PairingState {
        timeout(TEST_WAIT, async {
            loop {
                let snapshot = self.service.pair_state();
                if predicate(&snapshot) {
                    return snapshot;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }
}

async fn eventually(predicate: impl Fn() -> bool) {
    timeout(TEST_WAIT, async {
        while !predicate() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

fn is_request(state: &PairingState) -> bool {
    matches!(state, PairingState::Request { .. })
}

async fn begin(initiator: &PairDevice, responder: &PairDevice) -> String {
    initiator.open().await;
    responder.open().await;
    let id = initiator.find(responder).await;
    assert!(matches!(
        initiator.service.pair_with(&id),
        PairingState::WaitingAccept { .. }
    ));
    responder.wait(is_request).await;
    id
}

#[tokio::test]
async fn pairs_through_the_listener_after_slow_accept_and_keeps_receive_disabled_on_repair() {
    let a = PairDevice::new("Synthetic Alpha").await;
    let b = PairDevice::new("Synthetic Beta").await;

    for attempt in 0..2 {
        let candidate = begin(&a, &b).await;
        assert!(matches!(
            a.service.pair_with(&candidate),
            PairingState::WaitingAccept { .. }
        ));
        if attempt == 0 {
            let peer = *b
                .service
                .0
                .lifecycle
                .lock()
                .await
                .identity
                .as_ref()
                .unwrap()
                .spki();
            let client = connector_with_alpn(
                &DeliveryTls::new(
                    &DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap(),
                    Arc::new(std::sync::RwLock::new(HashSet::from([peer]))),
                )
                .unwrap(),
                PAIRING_ALPN,
            );
            let extra = TcpStream::connect(b.address).await.unwrap();
            let name = rustls::pki_types::ServerName::from(b.address.ip());
            assert!(timeout(TEST_WAIT, client.connect(name, extra))
                .await
                .unwrap()
                .is_err());
            assert!(matches!(
                b.service.pair_state(),
                PairingState::Request { .. }
            ));

            tokio::time::pause();
            tokio::time::advance(Duration::from_secs(11)).await;
            tokio::time::resume();
            assert!(matches!(
                a.service.pair_state(),
                PairingState::WaitingAccept { .. }
            ));
        }

        b.service.pair_accept(true);
        let compare = |state: &PairingState| matches!(state, PairingState::Compare { .. });
        let (left, right) = tokio::join!(a.wait(compare), b.wait(compare));
        assert!(matches!((left, right),
            (PairingState::Compare { code: a_code, peer_name: a_name, attempt: 1, .. },
             PairingState::Compare { code: b_code, peer_name: b_name, attempt: 1, .. })
                if a_code == b_code && a_name == b.name && b_name == a.name));
        assert!(a.service.peers().await.unwrap().is_empty() || attempt == 1);

        assert!(matches!(
            a.service.pair_confirm(true),
            PairingState::WaitingConfirm { .. }
        ));
        b.service.pair_confirm(true);
        a.wait(
            |state| matches!(state, PairingState::Paired { device_id, .. } if device_id == &b.id),
        )
        .await;
        b.wait(
            |state| matches!(state, PairingState::Paired { device_id, .. } if device_id == &a.id),
        )
        .await;
        eventually(|| a.memory.pairing().is_none() && b.memory.pairing().is_none()).await;

        let peers = a.service.peers().await.unwrap();
        assert_eq!(peers.len(), 1);
        assert_eq!(peers[0].receive_enabled, attempt == 0);
        change(&a.service, LanChange::Receive(b.id.clone(), false))
            .await
            .unwrap();
    }

    a.service.shutdown().await;
    b.service.shutdown().await;
}

#[tokio::test]
async fn reject_before_accept_preserves_all_attempts_and_confirmation_mismatch_uses_one() {
    let a = PairDevice::new("Synthetic Alpha").await;
    let b = PairDevice::new("Synthetic Beta").await;
    begin(&a, &b).await;
    b.service.pair_accept(false);

    let unspent = |state: &PairingState| {
        matches!(
            state,
            PairingState::Failed {
                attempts_left: 3,
                ..
            }
        )
    };
    a.wait(unspent).await;
    b.wait(|state| matches!(state, PairingState::Open { .. }))
        .await;
    assert_eq!(
        serde_json::to_value(a.service.pair_state()).unwrap()["reason"],
        "rejected"
    );
    assert!(a.memory.pairing().is_some() && b.memory.pairing().is_some());

    for remaining in (0..3).rev() {
        begin(&a, &b).await;
        b.service.pair_accept(true);
        let compare = |state: &PairingState| matches!(state, PairingState::Compare { attempt, .. } if *attempt == 3 - remaining);
        tokio::join!(a.wait(compare), b.wait(compare));
        a.service.pair_confirm(false);
        let failed = |state: &PairingState| matches!(state, PairingState::Failed { attempts_left, .. } if *attempts_left == remaining);
        a.wait(failed).await;
        b.wait(failed).await;
        let reason = serde_json::to_value(a.service.pair_state()).unwrap()["reason"].clone();
        assert_eq!(reason, if remaining == 0 { "limit" } else { "mismatch" });
    }
    eventually(|| a.memory.pairing().is_none() && b.memory.pairing().is_none()).await;
    assert!(a.service.peers().await.unwrap().is_empty());
    a.service.shutdown().await;
    b.service.shutdown().await;
}

#[tokio::test]
async fn deadline_at_request_and_lifecycle_edits_withdraw_pairing_txt() {
    let a = PairDevice::new("Synthetic Alpha").await;
    let b = PairDevice::new("Synthetic Beta").await;
    b.open().await;
    begin(&a, &b).await;
    eventually(|| a.memory.pairing().is_some() && b.memory.pairing().is_some()).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(121)).await;
    tokio::time::resume();
    let expired = b
        .wait(|state| matches!(state, PairingState::Failed { .. }))
        .await;
    assert_eq!(serde_json::to_value(expired).unwrap()["reason"], "expired");
    eventually(|| a.memory.pairing().is_none() && b.memory.pairing().is_none()).await;

    let original = b.memory.announcement().unwrap();
    b.open().await;
    eventually(|| b.memory.pairing().is_some()).await;
    let pause = b.service.suspend_receive().await;
    eventually(|| b.memory.pairing().is_none()).await;
    assert!(matches!(b.service.pair_state(), PairingState::Closed));
    assert_eq!(b.memory.announcement().unwrap(), original);
    drop(pause);

    b.open().await;
    eventually(|| b.memory.pairing().is_some()).await;
    assert!(matches!(
        b.service.pair_cancel().await,
        PairingState::Closed
    ));
    eventually(|| b.memory.pairing().is_none()).await;

    b.open().await;
    eventually(|| b.memory.pairing().is_some()).await;
    change(&b.service, LanChange::Enabled(false)).await.unwrap();
    assert!(b.memory.pairing().is_none() && b.memory.announcement().is_none());
    assert!(matches!(b.service.pair_state(), PairingState::Closed));
    a.service.shutdown().await;
    b.service.shutdown().await;
}

#[tokio::test]
async fn first_confirmer_can_cancel_before_the_other_device_confirms() {
    let a = PairDevice::new("Synthetic Alpha").await;
    let b = PairDevice::new("Synthetic Beta").await;
    begin(&a, &b).await;
    b.service.pair_accept(true);
    let compare = |state: &PairingState| matches!(state, PairingState::Compare { .. });
    tokio::join!(a.wait(compare), b.wait(compare));

    a.service.pair_confirm(true);
    assert!(matches!(
        a.service.pair_cancel().await,
        PairingState::Closed
    ));
    let remote = b
        .wait(|state| matches!(state, PairingState::Failed { .. }))
        .await;
    assert_eq!(
        serde_json::to_value(remote).unwrap()["reason"],
        "cancelledRemote"
    );
    assert!(a.service.peers().await.unwrap().is_empty());
    assert!(b.service.peers().await.unwrap().is_empty());
    eventually(|| a.memory.pairing().is_none()).await;
    a.service.shutdown().await;
    b.service.shutdown().await;
}

#[tokio::test]
async fn repeated_declines_close_the_responder_window() {
    let a = PairDevice::new("Synthetic Alpha").await;
    let b = PairDevice::new("Synthetic Beta").await;
    for refusal in 1..=3 {
        begin(&a, &b).await;
        b.service.pair_accept(false);
        a.wait(|state| {
            matches!(
                state,
                PairingState::Failed {
                    attempts_left: 3,
                    ..
                }
            )
        })
        .await;
        if refusal < 3 {
            b.wait(|state| matches!(state, PairingState::Open { .. }))
                .await;
        }
    }
    let limited = b
        .wait(|state| {
            matches!(
                state,
                PairingState::Failed {
                    attempts_left: 0,
                    ..
                }
            )
        })
        .await;
    assert_eq!(serde_json::to_value(limited).unwrap()["reason"], "limit");
    eventually(|| b.memory.pairing().is_none()).await;
    assert!(b.service.peers().await.unwrap().is_empty());
    a.service.shutdown().await;
    b.service.shutdown().await;
}
