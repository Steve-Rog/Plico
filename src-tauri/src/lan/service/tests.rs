use super::*;
use crate::db::test_support::memory_pool;
use crate::lan::discovery::memory::Memory;
use crate::lan::keystore::memory::MemoryKeyStore;

/// Never reads or changes the real firewall.
fn test_service(local: LocalPeer, factory: Factory) -> LanService {
    let open = Firewall {
        check: || Access::Open,
        allow: |_| Ok(()),
        remove: |_| Ok(()),
    };
    LanService::new(
        local,
        factory,
        || Ok(crate::lan::interfaces::Snapshot::default()),
        open,
    )
}

pub(super) fn test_service_with(firewall: Firewall, bind: BindListener) -> LanService {
    let mut service = test_service(is_local, Memory::default().factory());
    let config = &mut Arc::get_mut(&mut service.0).unwrap().discovery;
    config.firewall = firewall;
    config.bind = bind;
    service
}

pub(super) fn bind_loopback(_: Option<u16>) -> std::io::Result<(tokio::net::TcpListener, u16)> {
    let socket = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
    socket.set_nonblocking(true)?;
    let port = socket.local_addr()?.port();
    Ok((tokio::net::TcpListener::from_std(socket)?, port))
}

pub(super) fn load(
    bootstrap: &Path,
    service: &LanService,
    db: DatabaseState,
    key: &MemoryKeyStore,
) -> Lifecycle {
    Lifecycle::load(
        bootstrap,
        || DeviceIdentity::load_or_create(key),
        &service.0,
        db,
        Clipboard::default,
        |_| {},
    )
}

#[tokio::test]
async fn corrupt_peers_are_reported_and_reset_recovers_without_replacing_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let service = test_service(is_local, Memory::default().factory());
    let pool = DatabaseState::new(memory_pool().await);
    let key = MemoryKeyStore::default();
    let own = DeviceIdentity::load_or_create(&key).unwrap();
    let lan = lan_dir(dir.path());
    std::fs::create_dir(&lan).unwrap();
    let peers = lan.join("peers.json");
    std::fs::write(&peers, b"synthetic invalid peer file").unwrap();
    service
        .finish_initialization(load(dir.path(), &service, pool, &key), async |_| {})
        .await;

    let status = service.status().await;
    assert!(!status.available);
    assert!(!status.listening);
    assert!(matches!(status.problem, Some(Problem::PeerStoreUnreadable)));
    assert!(peers.exists());

    service
        .0
        .lifecycle
        .lock()
        .await
        .apply(&LanChange::Reset { turn_off: false }, &service.0.discovery)
        .await
        .1
        .unwrap();
    let status = service.status().await;
    assert!(status.available);
    assert!(status.problem.is_none());
    assert!(service.peers().await.is_empty());
    assert!(!peers.exists());
    assert_eq!(
        DeviceIdentity::load_or_create(&key).unwrap().device_id(),
        own.device_id()
    );
}

#[tokio::test]
async fn peers_reads_committed_snapshot_while_store_writer_is_queued() {
    let dir = tempfile::tempdir().unwrap();
    let service = test_service(is_local, Memory::default().factory());
    let pool = DatabaseState::new(memory_pool().await);
    let key = MemoryKeyStore::default();
    service
        .finish_initialization(load(dir.path(), &service, pool, &key), async |_| {})
        .await;
    let authorization = service
        .0
        .lifecycle
        .lock()
        .await
        .authorization()
        .unwrap()
        .clone();
    let gate = authorization.gate.read().await;
    let write = authorization.reset_trust();
    tokio::pin!(write);
    assert!(
        std::future::poll_fn(|cx| {
            use std::{future::Future, task::Poll};
            Poll::Ready(write.as_mut().poll(cx).is_pending())
        })
        .await
    );

    let peers = tokio::time::timeout(Duration::from_secs(1), service.peers())
        .await
        .expect("peer reads must not queue behind a store writer");
    assert!(peers.is_empty());
    assert!(service.0.lifecycle.try_lock().is_ok());

    drop(gate);
    write.await.unwrap();
}

#[test]
fn peer_edits_publish_only_real_changes() {
    let (publish, result) = Publish::peers_if(Ok(false));
    assert!(!publish.peers && !publish.status && result.is_ok());
    let (publish, _) = Publish::peers_if(Ok(true));
    assert!(publish.peers && !publish.status);
    let (publish, result) = Publish::peers_if(Err(AppError::user(Key::LanServiceUnavailable)));
    assert!(!publish.peers && result.is_err());
}

#[test]
fn problems_reach_the_frontend_as_lan_errors_with_their_code() {
    let error = AppError::from(Problem::StateUnreadable);
    let value = serde_json::to_value(&error).unwrap();
    assert_eq!(value["kind"], "Lan");
    assert_eq!(value["code"], "stateUnreadable");
    assert!(!value["message"].as_str().unwrap().is_empty());
    assert_eq!(
        serde_json::to_value(Problem::PeerStoreUnreadable).unwrap(),
        "peerStoreUnreadable"
    );
}

#[cfg(target_os = "macos")]
mod macos {
    mod pairing;
    use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::sync::Mutex as SyncMutex;

    use tokio::io::AsyncReadExt;
    use tokio::net::TcpStream;
    use tokio::time::timeout;

    use super::*;
    use crate::db::items::{find_item_by_id, insert_item, query_items};
    use crate::db::models::{ClipboardItem, ClipboardItemQuery};
    use crate::lan::delivery::client::{send_text, SendOutcome};
    use crate::lan::tls::tests::connector_with_alpn;
    use crate::lan::tls::{DeliveryTls, PAIRING_ALPN};

    const TEST_WAIT: Duration = Duration::from_secs(8);

    fn loopback_only(remote: SocketAddr, _interfaces: &[if_addrs::Interface]) -> bool {
        remote.ip().to_canonical().is_loopback()
    }

    async fn port(service: &LanService) -> u16 {
        service
            .0
            .lifecycle
            .lock()
            .await
            .listener
            .as_ref()
            .unwrap()
            .port()
    }

    async fn change(service: &LanService, change: LanChange) -> Result<()> {
        service
            .0
            .lifecycle
            .lock()
            .await
            .apply(&change, &service.0.discovery)
            .await
            .1
    }

    /// Creates an opted-in installation with a fresh in-memory discovery run.
    async fn permission_fixture() -> (tempfile::TempDir, LanService) {
        let dir = tempfile::tempdir().unwrap();
        let service = test_service(loopback_only, Memory::default().factory());
        let pool = DatabaseState::new(memory_pool().await);
        let key = MemoryKeyStore::default();
        service
            .finish_initialization(load(dir.path(), &service, pool, &key), async |_| {})
            .await;
        change(&service, LanChange::Enabled(true)).await.unwrap();
        (dir, service)
    }

    async fn discovery_run(service: &LanService) -> Arc<std::sync::atomic::AtomicBool> {
        service
            .0
            .lifecycle
            .lock()
            .await
            .discovery
            .as_ref()
            .unwrap()
            .resolved
            .clone()
    }

    /// Arms the production timer before moving the paused clock.
    async fn run_permission_timer(
        service: &LanService,
        original: Arc<std::sync::atomic::AtomicBool>,
    ) -> bool {
        let mut published = false;
        let timer =
            LanService::delayed_permission_recovery(Arc::downgrade(&service.0), original, |_| {
                published = true
            });
        {
            use std::{future::Future, task::Poll};
            tokio::pin!(timer);
            assert!(
                std::future::poll_fn(|cx| Poll::Ready(timer.as_mut().poll(cx).is_pending())).await
            );
            tokio::time::advance(Duration::from_secs(8)).await;
            timer.await;
        }
        published
    }

    #[tokio::test]
    async fn permission_timer_and_focus_each_restart_at_most_once() {
        let (_dir, service) = permission_fixture().await;
        tokio::time::pause();
        let original = discovery_run(&service).await;
        service.0.lifecycle.lock().await.permission_focus_retry = true;
        assert!(run_permission_timer(&service, original.clone()).await);
        let after_timer = discovery_run(&service).await;
        assert!(!Arc::ptr_eq(&original, &after_timer));
        assert!(!run_permission_timer(&service, after_timer.clone()).await);

        let mut lifecycle = service.0.lifecycle.lock().await;
        assert!(lifecycle.recover_on_focus(&service.0).await);
        assert!(!lifecycle.recover_on_focus(&service.0).await);
        assert!(lifecycle.listening());
        assert!(!Arc::ptr_eq(
            &after_timer,
            &lifecycle.discovery.as_ref().unwrap().resolved
        ));
    }

    #[tokio::test]
    async fn permission_timer_skips_a_stale_run_and_an_open_pairing_window() {
        let (_dir, service) = permission_fixture().await;
        tokio::time::pause();
        let original = discovery_run(&service).await;
        change(&service, LanChange::Enabled(false)).await.unwrap();
        change(&service, LanChange::Enabled(true)).await.unwrap();
        let replacement = discovery_run(&service).await;
        assert!(!run_permission_timer(&service, original).await);
        {
            let lifecycle = service.0.lifecycle.lock().await;
            lifecycle
                .open_pairing(&service.0.suspension, |_| {})
                .unwrap();
        }
        assert!(!run_permission_timer(&service, replacement.clone()).await);
        assert!(Arc::ptr_eq(&replacement, &discovery_run(&service).await));
        assert!(!service.0.lifecycle.lock().await.permission_timer_used);
        service.pair_cancel().await;
        replacement.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(!run_permission_timer(&service, replacement).await);
    }

    #[tokio::test]
    async fn permission_timer_leaves_delivery_sessions_and_send_lanes_running() {
        let (_dir, service) = permission_fixture().await;
        tokio::time::pause();
        let original = discovery_run(&service).await;
        let peer = DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap();
        let authorization = service
            .0
            .lifecycle
            .lock()
            .await
            .authorization()
            .unwrap()
            .clone();
        authorization
            .save_peer(PeerRecord::paired(
                *peer.spki(),
                DeviceName::try_from("Fixture peer".to_owned()).unwrap(),
            ))
            .await
            .unwrap();
        let session = authorization
            .start_receive(peer.device_id().clone(), authorization.subscribe())
            .await
            .unwrap();
        assert!(!run_permission_timer(&service, original.clone()).await);
        assert!(!session.cancelled());
        drop(session);

        service
            .0
            .sending
            .lock_or_recover()
            .insert(peer.device_id().clone());
        let lane = SendLane(&service.0, peer.device_id());
        assert!(!run_permission_timer(&service, original.clone()).await);
        drop(lane);
        assert!(run_permission_timer(&service, original).await);
    }

    #[tokio::test]
    async fn opt_in_survives_exit_and_disable_persists_off() {
        let dir = tempfile::tempdir().unwrap();
        let db = DatabaseState::new(memory_pool().await);
        let key = MemoryKeyStore::default();
        let service = test_service(loopback_only, Memory::default().factory());
        service
            .finish_initialization(load(dir.path(), &service, db.clone(), &key), async |_| {})
            .await;
        assert!(!service.status().await.enabled);

        change(&service, LanChange::Enabled(true)).await.unwrap();
        let addr = (Ipv4Addr::LOCALHOST, port(&service).await);
        change(&service, LanChange::Enabled(true)).await.unwrap();
        assert_eq!(addr.1, port(&service).await);
        let mut pending = TcpStream::connect(addr).await.unwrap();
        let ipv6 = TcpStream::connect((Ipv6Addr::LOCALHOST, addr.1))
            .await
            .unwrap();
        drop(ipv6);

        service.shutdown().await;
        let mut byte = [0];
        let closed = timeout(TEST_WAIT, pending.read(&mut byte)).await.unwrap();
        assert!(matches!(closed, Ok(0) | Err(_)));
        assert_eq!(
            TcpStream::connect(addr).await.unwrap_err().kind(),
            std::io::ErrorKind::ConnectionRefused
        );

        let restarted = test_service(loopback_only, Memory::default().factory());
        restarted
            .finish_initialization(load(dir.path(), &restarted, db, &key), async |_| {})
            .await;
        assert!(restarted.status().await.listening);
        let addr = (Ipv4Addr::LOCALHOST, port(&restarted).await);
        change(&restarted, LanChange::Enabled(false)).await.unwrap();
        assert!(!restarted.status().await.enabled);
        assert!(TcpStream::connect(addr).await.is_err());
        let saved = state::read(&lan_dir(dir.path()).join("state.json")).unwrap();
        assert!(!saved.enabled);
    }

    #[tokio::test]
    async fn unsupported_state_version_stays_intact() {
        let dir = tempfile::tempdir().unwrap();
        let state_dir = lan_dir(dir.path());
        std::fs::create_dir(&state_dir).unwrap();
        let path = state_dir.join("state.json");
        let bytes = br#"{"version":2,"enabled":true,"future":20}"#;
        std::fs::write(&path, bytes).unwrap();

        let key = MemoryKeyStore::default();
        let db = DatabaseState::new(memory_pool().await);
        let service = test_service(loopback_only, Memory::default().factory());
        service
            .finish_initialization(load(dir.path(), &service, db, &key), async |_| {})
            .await;
        let status = service.status().await;
        assert!(!status.enabled);
        assert!(!status.available);
        assert!(matches!(
            status.problem,
            Some(Problem::StateVersionUnsupported)
        ));
        assert!(change(&service, LanChange::Enabled(true)).await.is_err());
        change(&service, LanChange::Reset { turn_off: false })
            .await
            .unwrap();
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[tokio::test]
    async fn listener_delivers_to_the_replaced_managed_pool_and_pauses_for_backup() {
        let receiver_dir = tempfile::tempdir().unwrap();
        let managed = DatabaseState::new(memory_pool().await);
        let receiver_keys = MemoryKeyStore::default();
        let receiver_key = DeviceIdentity::load_or_create(&receiver_keys).unwrap();
        let receiver = test_service(loopback_only, Memory::default().factory());
        // An import can start while key loading is still in progress.
        let startup_pause = receiver.suspend_receive().await;
        let notifications = Arc::new(SyncMutex::new(Vec::new()));
        let received = notifications.clone();
        let loaded = Lifecycle::load(
            receiver_dir.path(),
            || DeviceIdentity::load_or_create(&receiver_keys),
            &receiver.0,
            managed.clone(),
            Clipboard::default,
            move |update| received.lock().unwrap().push(update),
        );

        let sender_dir = tempfile::tempdir().unwrap();
        let sender_pool = memory_pool().await;
        let sender_key = DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap();
        let sender_auth = Arc::new(Authorization::open(sender_dir.path()).unwrap());
        sender_auth.save_peer(peer(&receiver_key)).await.unwrap();
        sender_auth.set_enabled(true).await;

        let receiver_auth = loaded.authorization.clone().unwrap();
        receiver_auth.save_peer(peer(&sender_key)).await.unwrap();
        receiver.finish_initialization(loaded, async |_| {}).await;
        change(&receiver, LanChange::Enabled(true)).await.unwrap();

        let sender = DeliveryEndpoint::new(
            &sender_key,
            sender_auth.clone(),
            DatabaseState::new(sender_pool.clone()),
            Clipboard::default,
            |_| {},
        )
        .unwrap();
        let tls = DeliveryTls::new(&sender_key, sender_auth.trusted_spkis()).unwrap();
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port(&receiver).await));
        let sample = ClipboardItem::fixture("synthetic-lan-w1");
        insert_item(&sender_pool, &sample).await.unwrap();

        let pause = receiver.suspend_receive().await;
        drop(startup_pause);
        let send = || send_text(&sender, &sample.id, receiver_key.device_id(), addr);
        assert_eq!(timeout(TEST_WAIT, send()).await.unwrap(), SendOutcome::Busy);
        assert!(notifications.lock().unwrap().is_empty());

        let replacement = memory_pool().await;
        let old_pool = managed.pool().await;
        managed
            .close_and_replace(|| async { Ok(replacement.clone()) })
            .await
            .unwrap();
        assert!(old_pool.is_closed());
        drop(pause);
        assert_eq!(
            timeout(TEST_WAIT, send()).await.unwrap(),
            SendOutcome::Delivered
        );
        let cards = query_items(&replacement, &ClipboardItemQuery::default())
            .await
            .unwrap();
        assert_eq!(cards.len(), 1);
        let saved = find_item_by_id(&replacement, &cards[0].id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(saved.content, sample.content);
        assert_eq!(
            cards[0].source_device_id.as_deref(),
            Some(sender_key.device_id().as_str())
        );
        assert_eq!(notifications.lock().unwrap().len(), 1);

        let pairing = connector_with_alpn(&tls, PAIRING_ALPN);
        let socket = TcpStream::connect(addr).await.unwrap();
        let name = rustls::pki_types::ServerName::from(addr.ip());
        assert!(timeout(TEST_WAIT, pairing.connect(name, socket))
            .await
            .unwrap()
            .is_err());

        let mut active = tls
            .connect(TcpStream::connect(addr).await.unwrap(), receiver_key.spki())
            .await
            .unwrap();
        let session = receiver_auth
            .start_receive(sender_key.device_id().clone(), receiver_auth.subscribe())
            .await
            .unwrap();
        change(&receiver, LanChange::Reset { turn_off: false })
            .await
            .unwrap();
        assert!(session.cancelled());
        assert!(receiver.peers().await.is_empty());
        let status = receiver.status().await;
        assert!(status.enabled);
        assert!(status.listening);
        assert_eq!(port(&receiver).await, addr.port());
        let saved = state::read(&lan_dir(receiver_dir.path()).join("state.json")).unwrap();
        assert!(saved.enabled);
        let mut byte = [0];
        let closed = timeout(TEST_WAIT, active.read(&mut byte)).await.unwrap();
        assert!(matches!(closed, Ok(0) | Err(_)));
        assert_eq!(
            DeviceIdentity::load_or_create(&receiver_keys)
                .unwrap()
                .device_id(),
            receiver_key.device_id()
        );
    }

    #[tokio::test]
    async fn saved_opt_in_survives_reset_and_resumes_after_bad_peers() {
        let dir = tempfile::tempdir().unwrap();
        let lan = lan_dir(dir.path());
        std::fs::create_dir(&lan).unwrap();
        let on = SavedChoices {
            enabled: true,
            ..SavedChoices::default()
        };
        state::write(&lan.join("state.json"), on).unwrap();
        std::fs::write(lan.join("peers.json"), b"synthetic invalid peer file").unwrap();
        let db = DatabaseState::new(memory_pool().await);
        let key = MemoryKeyStore::default();
        let service = test_service(loopback_only, Memory::default().factory());
        service
            .finish_initialization(load(dir.path(), &service, db, &key), async |_| {})
            .await;

        let status = service.status().await;
        assert!(status.enabled);
        assert!(!status.listening);
        assert_eq!(status.problem, Some(Problem::PeerStoreUnreadable));

        change(&service, LanChange::Reset { turn_off: false })
            .await
            .unwrap();
        let status = service.status().await;
        assert!(status.enabled);
        assert!(status.listening);
        assert!(status.problem.is_none());
        assert_eq!(state::read(&lan.join("state.json")).unwrap(), on);
    }

    #[tokio::test]
    async fn disable_ends_open_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let db = DatabaseState::new(memory_pool().await);
        let key = MemoryKeyStore::default();
        let service = test_service(loopback_only, Memory::default().factory());
        let loaded = load(dir.path(), &service, db, &key);
        let authorization = loaded.authorization.clone().unwrap();
        let peer_key = DeviceIdentity::load_or_create(&MemoryKeyStore::default()).unwrap();
        authorization.save_peer(peer(&peer_key)).await.unwrap();
        service.finish_initialization(loaded, async |_| {}).await;
        change(&service, LanChange::Enabled(true)).await.unwrap();

        let session = authorization
            .start_receive(peer_key.device_id().clone(), authorization.subscribe())
            .await
            .unwrap();
        change(&service, LanChange::Enabled(false)).await.unwrap();
        assert!(session.cancelled());
        assert!(!service.status().await.listening);
        assert_eq!(service.peers().await.len(), 1);
    }

    #[tokio::test]
    async fn failed_persist_leaves_the_opt_in_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let db = DatabaseState::new(memory_pool().await);
        let key = MemoryKeyStore::default();
        let service = test_service(loopback_only, Memory::default().factory());
        service
            .finish_initialization(load(dir.path(), &service, db, &key), async |_| {})
            .await;
        // A directory in place of the state file makes the atomic write fail after binding.
        std::fs::create_dir_all(lan_dir(dir.path()).join("state.json")).unwrap();

        assert!(change(&service, LanChange::Enabled(true)).await.is_err());
        let status = service.status().await;
        assert!(!status.enabled);
        assert!(!status.listening);
    }

    fn peer(key: &DeviceIdentity) -> PeerRecord {
        PeerRecord::paired(
            *key.spki(),
            DeviceName::try_from("Synthetic test device".to_owned()).unwrap(),
        )
    }
    /// Waits for the discovery worker without requiring real multicast or checking wall-clock order.
    async fn wait_for<T>(mut value: impl FnMut() -> Option<T>) -> T {
        timeout(TEST_WAIT, async {
            loop {
                if let Some(value) = value() {
                    return value;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn restart_bind_failure_keeps_opt_in_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::default();
        let mut service = test_service(loopback_only, memory.factory());
        let loaded = load(
            dir.path(),
            &service,
            DatabaseState::new(memory_pool().await),
            &MemoryKeyStore::default(),
        );
        service.finish_initialization(loaded, async |_| {}).await;
        change(&service, LanChange::Enabled(true)).await.unwrap();
        wait_for(|| memory.announcement()).await;
        Arc::get_mut(&mut service.0).unwrap().discovery.bind =
            |_| Err(std::io::ErrorKind::AddrInUse.into());
        assert!(change(&service, LanChange::Restart).await.is_err());
        let status = service.status().await;
        assert!(status.enabled);
        assert!(!status.listening);
        assert!(memory.announcement().is_none());
        Arc::get_mut(&mut service.0).unwrap().discovery.bind = Listener::bind;
        change(&service, LanChange::Restart).await.unwrap();
        assert!(service.status().await.listening);
        service.shutdown().await;
    }

    async fn current_network(service: &LanService) -> crate::lan::discovery::Network {
        let lifecycle = service.0.lifecycle.lock().await;
        lifecycle.discovery.as_ref().unwrap().routes.network.clone()
    }

    #[tokio::test]
    async fn discovery_announces_the_bound_port_and_withdraws_on_disable_and_exit() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::default();
        let service = test_service(loopback_only, memory.factory());
        let loaded = load(
            dir.path(),
            &service,
            DatabaseState::new(memory_pool().await),
            &MemoryKeyStore::default(),
        );
        service.finish_initialization(loaded, async |_| {}).await;

        change(&service, LanChange::Enabled(true)).await.unwrap();
        let first = wait_for(|| memory.announcement()).await;
        assert_eq!(first.0.len(), 17);
        assert_eq!(first.1, port(&service).await);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, first.1))
            .await
            .is_ok());

        change(&service, LanChange::Reset { turn_off: false })
            .await
            .unwrap();
        assert_eq!(memory.announcement().as_ref(), Some(&first));
        change(&service, LanChange::Enabled(false)).await.unwrap();
        assert!(memory.announcement().is_none());
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, first.1))
            .await
            .is_err());

        change(&service, LanChange::Enabled(true)).await.unwrap();
        let second = wait_for(|| memory.announcement()).await;
        assert_ne!(second.0, first.0);
        assert_ne!(second.1, first.1);
        assert_eq!(second.1, port(&service).await);
        let network = current_network(&service).await;
        network.connect_error(std::io::ErrorKind::HostUnreachable);
        network.connect_error(std::io::ErrorKind::HostUnreachable);
        assert!(!network.denied());
        network.connect_error(std::io::ErrorKind::HostUnreachable);
        assert_eq!(
            service.status().await.problem,
            Some(Problem::LocalNetworkDenied)
        );
        network.authenticated();
        assert_eq!(service.status().await.problem, None);
        for _ in 0..3 {
            network.connect_error(std::io::ErrorKind::HostUnreachable);
        }
        assert_eq!(service.status().await.problem, None);

        // A restart checks the permission again, from a clean count.
        change(&service, LanChange::Restart).await.unwrap();
        let third = wait_for(|| memory.announcement()).await;
        assert_ne!(third.0, second.0);
        assert_ne!(third.1, second.1);
        assert_eq!(service.status().await.problem, None);
        let network = current_network(&service).await;
        for _ in 0..3 {
            network.connect_error(std::io::ErrorKind::HostUnreachable);
        }
        assert_eq!(
            service.status().await.problem,
            Some(Problem::LocalNetworkDenied)
        );
        service.shutdown().await;
        assert!(memory.announcement().is_none());
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, third.1))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn failed_announce_and_overflow_restart_without_rebinding_the_listener() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::default();
        memory.fail_next_announce();
        let service = test_service(loopback_only, memory.factory());
        let db = DatabaseState::new(memory_pool().await);
        let keys = MemoryKeyStore::default();
        service
            .finish_initialization(load(dir.path(), &service, db, &keys), async |_| {})
            .await;
        change(&service, LanChange::Enabled(true)).await.unwrap();
        let address = (Ipv4Addr::LOCALHOST, port(&service).await);
        wait_for(|| (memory.starts() == 1).then_some(())).await;
        assert!(memory.announcement().is_none());
        assert!(service.status().await.listening);
        assert!(TcpStream::connect(address).await.is_ok());

        tokio::time::pause();
        let first = wait_for(|| memory.announcement()).await;
        assert_eq!(memory.starts(), 2);
        memory.overflow();
        wait_for(|| memory.announcement().is_none().then_some(())).await;
        tokio::time::resume();
        assert!(TcpStream::connect(address).await.is_ok());

        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(10)).await;
        let second = wait_for(|| memory.announcement()).await;
        tokio::time::resume();
        assert_eq!(memory.starts(), 3);
        assert_eq!(first, second);
        assert_eq!(port(&service).await, address.1);
        service.shutdown().await;
    }

    #[tokio::test]
    async fn discovery_marks_only_identified_peers_online_and_coalesces_updates() {
        let dir = tempfile::tempdir().unwrap();
        let remote_dir = tempfile::tempdir().unwrap();
        let local_keys = MemoryKeyStore::default();
        let local_key = DeviceIdentity::load_or_create(&local_keys).unwrap();
        let remote_keys = MemoryKeyStore::default();
        let remote_key = DeviceIdentity::load_or_create(&remote_keys).unwrap();
        let memory = Memory::default();
        let local = test_service(loopback_only, memory.factory());
        let remote = test_service(loopback_only, Memory::default().factory());
        let db = DatabaseState::new(memory_pool().await);
        let mut changes = local.0.discovery.changed.subscribe();
        let local_state = load(dir.path(), &local, db.clone(), &local_keys);
        let local_trust = local_state.authorization().unwrap();
        local_trust.save_peer(peer(&remote_key)).await.unwrap();
        let remote_state = load(remote_dir.path(), &remote, db.clone(), &remote_keys);
        remote_state
            .authorization()
            .unwrap()
            .save_peer(peer(&local_key))
            .await
            .unwrap();
        local.finish_initialization(local_state, async |_| {}).await;
        remote
            .finish_initialization(remote_state, async |_| {})
            .await;
        change(&local, LanChange::Enabled(true)).await.unwrap();
        change(&remote, LanChange::Enabled(true)).await.unwrap();
        wait_for(|| memory.announcement()).await;
        assert!(!local.peers().await[0].online);

        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port(&remote).await));
        for _ in 0..4 {
            memory.resolve("remote", address);
        }
        timeout(TEST_WAIT, changes.changed())
            .await
            .unwrap()
            .unwrap();
        let peers = local.peers().await;
        assert_eq!(peers[0].device_id, *remote_key.device_id());
        assert!(peers[0].online);
        tokio::time::pause();
        let interrupted = tokio::time::Instant::now();
        memory.overflow();
        timeout(Duration::from_secs(1), changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(!local.peers().await[0].online);
        wait_for(|| memory.announcement()).await;
        assert!(tokio::time::Instant::now() - interrupted < Duration::from_secs(6));
        tokio::time::resume();
        memory.resolve("remote", address);
        timeout(Duration::from_secs(2), changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(local.peers().await[0].online);

        memory.resolve("remote-alias", address);
        memory.goodbye("remote");
        assert!(timeout(Duration::from_millis(650), changes.changed())
            .await
            .is_err());
        assert!(local.peers().await[0].online);

        change(&remote, LanChange::Remove(local_key.device_id().clone()))
            .await
            .unwrap();
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(30)).await;
        tokio::time::resume();
        timeout(TEST_WAIT, changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(!local.peers().await[0].online);
        assert!(remote.status().await.listening);

        let remote_trust = remote
            .0
            .lifecycle
            .lock()
            .await
            .authorization()
            .unwrap()
            .clone();
        remote_trust.save_peer(peer(&local_key)).await.unwrap();
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(30)).await;
        tokio::time::resume();
        timeout(TEST_WAIT, changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(local.peers().await[0].online);

        memory.goodbye("remote-alias");
        timeout(TEST_WAIT, changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(!local.peers().await[0].online);

        let pool = db.pool().await;
        assert!(query_items(&pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
            .is_empty());
        let sample = ClipboardItem::fixture("synthetic-w2b");
        insert_item(&pool, &sample).await.unwrap();
        let id = remote_key.device_id();
        use crate::lan::SendResult;
        assert_eq!(local.send(&sample.id, id).await, SendResult::Offline);
        let routes = local
            .0
            .lifecycle
            .lock()
            .await
            .discovery
            .as_ref()
            .unwrap()
            .routes
            .clone();
        memory.resolve("again", address);
        // Probe cooldown survives a goodbye. A manual send can still use the hint.
        wait_for(|| routes.allows(address).then_some(())).await;
        assert!(local.0.sending.lock_or_recover().insert(id.clone()));
        assert_eq!(local.send(&sample.id, id).await, SendResult::Busy);
        local.0.sending.lock_or_recover().remove(id);
        assert_eq!(local.send(&sample.id, id).await, SendResult::Delivered);
        timeout(TEST_WAIT, changes.changed())
            .await
            .unwrap()
            .unwrap();
        assert!(local.peers().await[0].online);
        change(&local, LanChange::Enabled(false)).await.unwrap();
        assert_eq!(local.send(&sample.id, id).await, SendResult::Cancelled);
        local.shutdown().await;
        remote.shutdown().await;
    }
}
