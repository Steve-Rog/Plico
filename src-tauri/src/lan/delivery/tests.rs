use std::net::{Ipv4Addr, SocketAddr};

use chrono::Utc;
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};
use sqlx::SqlitePool;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::super::client::{send_text, SendOutcome};
use super::super::traffic::RECEIPT_TTL;
use super::*;
use crate::db::apps::upsert_app;
use crate::db::init::MIGRATOR;
use crate::db::items::{find_item_by_id, insert_item, query_items};
use crate::db::models::{
    ClipboardApp, ClipboardItem, ClipboardItemQuery, ClipboardKind, ClipboardSubKind,
};
use crate::db::test_support::memory_pool;
use crate::lan::peers::PeerRecord;
use crate::lan::tls::tests::{connector_with_alpn, identity};
use crate::settings::Filters;

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const FIXTURE_TEXT: &str = "Synthetic clipboard text · 🧪 \nescaped \"\\ content";
const RECEIVE_OFF: Outcome = Outcome::Refused {
    reason: RefusalReason::ReceiveOff,
};

struct Device {
    name: &'static str,
    key: DeviceIdentity,
    peers: Arc<PeerStore>,
    pool: SqlitePool,
    server: Arc<DeliveryServer>,
    refreshes: Arc<Mutex<Vec<ClipboardUpdated>>>,
    _temp: TempDir,
}

impl Device {
    async fn new(name: &'static str, file_db: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let pool = if file_db {
            file_pool(&temp).await
        } else {
            memory_pool().await
        };
        let peers = Arc::new(PeerStore::open(temp.path()).unwrap());
        let key = identity().unwrap();
        let refreshes = Arc::new(Mutex::new(Vec::new()));
        let received = refreshes.clone();
        let server = Arc::new(
            DeliveryServer::new(
                &key,
                peers.clone(),
                Arc::new(DatabaseState::new(pool.clone())),
                Capture::default(),
                move |refresh| received.lock().unwrap().push(refresh),
            )
            .unwrap(),
        );
        server.set_enabled(true).await;

        Self {
            name,
            key,
            peers,
            pool,
            server,
            refreshes,
            _temp: temp,
        }
    }

    fn trust(&self, other: &Self) {
        let peer = PeerRecord::paired(other.key.spki(), other.name.to_owned().try_into().unwrap());
        self.peers.save(peer.unwrap()).unwrap();
    }

    async fn cards(&self) -> Vec<ClipboardItem> {
        query_items(&self.pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
    }

    async fn connect(&self, addr: SocketAddr, other: &Self) -> io::Result<TlsStream<TcpStream>> {
        self.server
            .tls
            .connect(TcpStream::connect(addr).await?, other.key.spki())
            .await
    }

    async fn send(&self, addr: SocketAddr, other: &Self, card: &ClipboardItem) -> SendOutcome {
        self.send_with_filters(addr, other, card, &Filters::default())
            .await
    }

    async fn send_with_filters(
        &self,
        addr: SocketAddr,
        other: &Self,
        card: &ClipboardItem,
        filters: &Filters,
    ) -> SendOutcome {
        send_text(
            &self.server.tls,
            &self.peers,
            &self.server.db,
            filters,
            &card.id,
            other.key.device_id(),
            addr,
        )
        .await
    }
}

async fn file_pool(temp: &TempDir) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(temp.path().join("history.sqlite"))
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePool::connect_with(options).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    pool
}

async fn pair(receiver_file_db: bool) -> (Device, Device) {
    let a = Device::new("Device A", false).await;
    let b = Device::new("Device B", receiver_file_db).await;
    a.trust(&b);
    b.trust(&a);
    (a, b)
}

async fn listener() -> TcpListener {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap()
}

async fn serve(server: &Arc<DeliveryServer>, listener: &TcpListener) -> JoinHandle<io::Result<()>> {
    let server = server.clone();
    let socket = timeout(TEST_TIMEOUT, listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    tokio::spawn(async move { server.handle(socket).await })
}

async fn finish(task: JoinHandle<io::Result<()>>) -> io::Result<()> {
    timeout(TEST_TIMEOUT, task).await.unwrap().unwrap()
}

fn card(id: &str, text: &str) -> ClipboardItem {
    ClipboardItem {
        content: text.to_owned(),
        content_hash: crate::db::items::content_hash(ClipboardKind::Text, text),
        ..ClipboardItem::fixture(id)
    }
}

async fn exchange(sender: &Device, receiver: &Device, item: &ClipboardItem) -> SendOutcome {
    let listener = listener().await;
    let address = listener.local_addr().unwrap();
    let (outcome, handler) = timeout(TEST_TIMEOUT, async {
        tokio::join!(
            sender.send(address, receiver, item),
            serve(&receiver.server, &listener)
        )
    })
    .await
    .unwrap();
    finish(handler).await.unwrap();
    outcome
}

async fn raw_request(sender: &Device, receiver: &Device, id: TransferId, text: &str) -> Outcome {
    let listener = listener().await;
    let address = listener.local_addr().unwrap();
    let (stream, handler) = tokio::join!(
        sender.connect(address, receiver),
        serve(&receiver.server, &listener),
    );
    let mut stream = stream.unwrap();
    wire::write_request(&mut stream, id, text).await.unwrap();
    let reply: Reply = timeout(TEST_TIMEOUT, wire::read_frame(&mut stream))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply.transfer_id, id);
    assert_eq!(reply.v, wire::VERSION);
    finish(handler).await.unwrap();
    reply.outcome
}

#[tokio::test]
async fn paired_devices_deliver_in_both_directions_with_provenance() {
    let (a, b) = pair(false).await;
    for (sender, receiver) in [(&a, &b), (&b, &a)] {
        let mut item = card(sender.name, "synthetic HTML source");
        item.sub_kind = Some(ClipboardSubKind::Html);
        item.search_text = Some(format!("{FIXTURE_TEXT} from {}", sender.name));
        insert_item(&sender.pool, &item).await.unwrap();

        assert_eq!(
            exchange(sender, receiver, &item).await,
            SendOutcome::Delivered
        );
        let rows = receiver.cards().await;
        let row = rows
            .iter()
            .find(|row| row.source_device_id.is_some())
            .unwrap();
        let received = find_item_by_id(&receiver.pool, &row.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(Some(received.content.as_str()), item.search_text.as_deref());
        assert_eq!(
            received.source_device_id.as_deref(),
            Some(sender.key.device_id())
        );
        assert_eq!(received.source_device_name.as_deref(), Some(sender.name));
        assert_eq!(received.use_count, 0);
        let refreshes = receiver.refreshes.lock().unwrap();
        assert_eq!(refreshes.len(), 1);
        assert!(refreshes[0].cache_only_previews);
    }
}

#[tokio::test]
async fn lost_reply_retries_same_transfer_and_bumps_existing_card_once() {
    let (a, b) = pair(true).await;
    let sent = card("outgoing", FIXTURE_TEXT);
    let existing = card("existing", FIXTURE_TEXT);
    insert_item(&a.pool, &sent).await.unwrap();
    insert_item(&b.pool, &existing).await.unwrap();
    let listener = listener().await;
    let address = listener.local_addr().unwrap();

    let receiver = async {
        // Run the production receive path through commit, then drop the socket before its reply.
        let (mut stream, mut session, permit) = b
            .server
            .accept(listener.accept().await.unwrap().0)
            .await
            .unwrap();
        let first = b.server.receive(&mut stream, &mut session).await.unwrap();
        assert_eq!(first.outcome, Outcome::Delivered);
        let bumped = find_item_by_id(&b.pool, &existing.id)
            .await
            .unwrap()
            .unwrap();
        assert!(bumped.updated_at > existing.updated_at);
        drop((stream, session, permit));

        finish(serve(&b.server, &listener).await).await.unwrap();
        let rows = b.cards().await;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].updated_at, bumped.updated_at);
        assert_eq!(rows[0].use_count, existing.use_count);
        assert_eq!(b.refreshes.lock().unwrap().len(), 1);
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &sent), receiver)
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::Delivered);
    b.pool.close().await;
}

#[tokio::test]
async fn receipt_prevents_recreation_until_it_expires() {
    let (a, b) = pair(false).await;
    let id = TransferId::random().unwrap();
    assert_eq!(
        raw_request(&a, &b, id, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    sqlx::query("DELETE FROM clipboard_items")
        .execute(&b.pool)
        .await
        .unwrap();
    assert_eq!(
        raw_request(&a, &b, id, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    assert!(b.cards().await.is_empty());

    tokio::time::pause();
    tokio::time::advance(RECEIPT_TTL).await;
    tokio::time::resume();

    assert_eq!(
        raw_request(&a, &b, id, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    assert_eq!(b.cards().await.len(), 1);
}

#[tokio::test]
async fn concurrent_equal_sends_share_one_card_in_a_file_database() {
    let (a, b) = pair(true).await;
    let c = Device::new("Device C", false).await;
    c.trust(&b);
    b.trust(&c);
    let item = card("simultaneous", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    insert_item(&c.pool, &item).await.unwrap();

    let (left, right) = tokio::join!(exchange(&a, &b, &item), exchange(&c, &b, &item));
    assert_eq!(
        (left, right),
        (SendOutcome::Delivered, SendOutcome::Delivered)
    );
    let rows = b.cards().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].use_count, 0);
    b.pool.close().await;
}

#[tokio::test]
async fn matching_sensitive_card_is_delivered_without_an_update() {
    let (a, b) = pair(false).await;
    let existing = ClipboardItem {
        is_sensitive: true,
        ..card("masked", FIXTURE_TEXT)
    };
    insert_item(&b.pool, &existing).await.unwrap();

    let id = TransferId::random().unwrap();
    assert_eq!(
        raw_request(&a, &b, id, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    let rows = b.cards().await;
    assert_eq!(rows[0].updated_at, existing.updated_at);
    assert_eq!(rows[0].use_count, existing.use_count);
    assert!(rows[0].is_sensitive);
    assert!(rows[0].source_device_id.is_none());
    assert!(b.refreshes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn database_contention_returns_busy_before_the_reply_deadline() {
    let (a, b) = pair(true).await;
    let item = card("held-write", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let transaction = b.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    assert_eq!(exchange(&a, &b, &item).await, SendOutcome::Busy);
    transaction.rollback().await.unwrap();
    assert!(b.cards().await.is_empty());
    b.pool.close().await;
}

#[tokio::test]
async fn receiving_can_be_disabled_for_one_peer_or_for_lan() {
    let (a, b) = pair(false).await;
    let peer = a.key.device_id().to_owned();
    assert!(b
        .server
        .set_receive_enabled(peer.clone(), false)
        .await
        .unwrap());
    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        RECEIVE_OFF
    );

    assert!(b.server.set_receive_enabled(peer, true).await.unwrap());
    b.server.set_enabled(false).await;
    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        RECEIVE_OFF
    );
    assert!(b.cards().await.is_empty());
}

#[tokio::test]
async fn removal_or_lan_disable_ends_a_connection_with_a_partial_body() {
    for remove in [true, false] {
        let (a, b) = pair(false).await;
        let listener = listener().await;
        let (stream, handler) = tokio::join!(
            a.connect(listener.local_addr().unwrap(), &b),
            serve(&b.server, &listener),
        );
        let mut stream = stream.unwrap();
        let header = header_json(TransferId::random().unwrap(), wire::VERSION, 100);
        wire::write_frame(&mut stream, &header).await.unwrap();
        stream.write_all(b"partial body").await.unwrap();
        stream.flush().await.unwrap();

        wait_for(|| b.server.connections.available_permits() < MAX_CONNECTIONS).await;
        if remove {
            assert!(b
                .server
                .remove_peer(a.key.device_id().to_owned())
                .await
                .unwrap());
            assert!(b.peers.find(a.key.device_id()).is_none());
        } else {
            b.server.set_enabled(false).await;
        }

        assert_eq!(
            finish(handler).await.unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert!(
            timeout(TEST_TIMEOUT, wire::read_frame::<Reply>(&mut stream))
                .await
                .unwrap()
                .is_err()
        );
        assert!(b.cards().await.is_empty());
    }
}

#[tokio::test]
async fn unknown_sender_is_not_paired_and_wrong_alpn_is_refused() {
    let (a, b) = pair(false).await;
    assert!(b
        .server
        .remove_peer(a.key.device_id().to_owned())
        .await
        .unwrap());
    let item = card("unknown-sender", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let (outcome, handler) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &item), serve(&b.server, &endpoint))
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::NotPaired);
    assert!(finish(handler).await.is_err());

    b.trust(&a);
    let pairing = connector_with_alpn(&a.server.tls, b"plico-pair/1");
    let (outcome, handler) = tokio::join!(
        async {
            let name = rustls::pki_types::ServerName::from(Ipv4Addr::LOCALHOST);
            pairing
                .connect(name, TcpStream::connect(address).await.unwrap())
                .await
        },
        serve(&b.server, &endpoint),
    );
    assert!(outcome.is_err());
    assert!(finish(handler).await.is_err());
    assert!(b.cards().await.is_empty());
}

fn header_json(id: TransferId, v: u32, len: u64) -> serde_json::Value {
    json!({ "v": v, "transfer_id": id, "kind": "text", "len": len })
}

#[tokio::test]
async fn rejects_unbounded_or_malformed_requests_and_negotiates_version() {
    let (a, b) = pair(false).await;
    let id = TransferId::random().unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let mut extra = header_json(id, wire::VERSION, 1);
    extra["extra"] = json!(true);

    for (header, bytes, expected) in [
        (None, &[][..], None),
        (Some(extra), &[][..], None),
        (Some(header_json(id, wire::VERSION, 1)), &[0xff][..], None),
        (
            Some(header_json(id, wire::VERSION + 1, 1)),
            &[][..],
            Some(Outcome::Incompatible),
        ),
        (
            Some(header_json(id, wire::VERSION, MAX_RECEIVE_TEXT_BYTES + 1)),
            &[][..],
            Some(Outcome::Refused {
                reason: RefusalReason::TooLarge,
            }),
        ),
    ] {
        let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.server, &endpoint));
        let mut stream = stream.unwrap();
        if let Some(header) = header {
            wire::write_frame(&mut stream, &header).await.unwrap();
            stream.write_all(bytes).await.unwrap();
        } else {
            stream
                .write_u32(wire::MAX_FRAME_BYTES as u32 + 1)
                .await
                .unwrap();
        }
        stream.flush().await.unwrap();

        let reply: io::Result<Reply> = timeout(TEST_TIMEOUT, wire::read_frame(&mut stream))
            .await
            .unwrap();
        if let Some(outcome) = expected {
            let reply = reply.unwrap();
            assert_eq!(reply.outcome, outcome);
            assert_eq!(reply.transfer_id, id);
            finish(handler).await.unwrap();
        } else {
            assert!(reply.is_err());
            assert_eq!(
                finish(handler).await.unwrap_err().kind(),
                io::ErrorKind::InvalidData
            );
        }
    }
    assert!(b.cards().await.is_empty());
}

#[tokio::test]
async fn rate_limit_returns_busy_and_keeps_a_previous_receipt() {
    let (a, b) = pair(false).await;
    let first = TransferId::random().unwrap();
    assert_eq!(
        raw_request(&a, &b, first, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    for _ in 1..30 {
        assert_eq!(
            raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
            Outcome::Delivered,
        );
    }

    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        Outcome::Busy
    );
    assert_eq!(
        raw_request(&a, &b, first, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    assert_eq!(b.refreshes.lock().unwrap().len(), 30);
}

async fn wait_for(mut condition: impl FnMut() -> bool) {
    timeout(TEST_TIMEOUT, async {
        while !condition() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn caps_established_connections_and_pending_handshakes_separately() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let mut clients = Vec::new();
    let mut handlers = Vec::new();

    for _ in 0..MAX_CONNECTIONS {
        let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.server, &endpoint));
        clients.push(stream.unwrap());
        handlers.push(handler);
    }
    wait_for(|| b.server.connections.available_permits() == 0).await;
    let (_, over_limit) = tokio::join!(a.connect(address, &b), serve(&b.server, &endpoint));
    assert_eq!(
        finish(over_limit).await.unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    let mut pending = Vec::new();
    for _ in 0..MAX_HANDSHAKES {
        pending.push(TcpStream::connect(address).await.unwrap());
        handlers.push(serve(&b.server, &endpoint).await);
    }
    wait_for(|| b.server.handshakes.available_permits() == 0).await;
    let _extra = TcpStream::connect(address).await.unwrap();
    let excess = serve(&b.server, &endpoint).await;
    assert_eq!(
        finish(excess).await.unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );

    b.server.set_enabled(false).await;
    for handler in handlers {
        assert_eq!(
            finish(handler).await.unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
    }
    drop((pending, clients));
}

#[tokio::test]
async fn stalled_handshake_hits_its_deadline() {
    let b = Device::new("Receiver", false).await;
    let endpoint = listener().await;
    let _stall = TcpStream::connect(endpoint.local_addr().unwrap())
        .await
        .unwrap();
    let handler = serve(&b.server, &endpoint).await;

    tokio::time::pause();
    wait_for(|| b.server.handshakes.available_permits() == MAX_HANDSHAKES - 1).await;
    tokio::time::advance(HANDSHAKE_TIMEOUT).await;
    assert_eq!(
        handler.await.unwrap().unwrap_err().kind(),
        io::ErrorKind::TimedOut
    );
    assert_eq!(b.server.handshakes.available_permits(), MAX_HANDSHAKES);
}

#[tokio::test]
async fn outbound_refusals_do_not_connect() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let addr = endpoint.local_addr().unwrap();
    let source = ClipboardApp {
        id: "org.example.private-editor".into(),
        name: "Synthetic app".into(),
        icon_file: None,
        platform: crate::db::models::Platform::Windows,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };
    upsert_app(&a.pool, &source).await.unwrap();
    let filters = Filters {
        excluded_app_ids: vec![source.id.to_uppercase()],
    };
    let huge_text = "é".repeat(MAX_RECEIVE_TEXT_BYTES as usize / 2 + 1);

    for (item, expected) in [
        (
            ClipboardItem {
                is_sensitive: true,
                ..card("masked", FIXTURE_TEXT)
            },
            SendOutcome::Sensitive,
        ),
        (
            ClipboardItem {
                source_app_id: Some(source.id),
                platform: source.platform,
                ..card("excluded", FIXTURE_TEXT)
            },
            SendOutcome::Sensitive,
        ),
        (card("oversize", &huge_text), SendOutcome::TooLarge),
        (
            ClipboardItem {
                kind: ClipboardKind::Image,
                ..card("image", "synthetic.png")
            },
            SendOutcome::NotText,
        ),
        (
            ClipboardItem {
                sub_kind: Some(ClipboardSubKind::Rtf),
                ..card("no-plain-form", "synthetic RTF")
            },
            SendOutcome::NotText,
        ),
        (
            card("secret", "-----BEGIN PRIVATE KEY-----"),
            SendOutcome::Sensitive,
        ),
        (
            card("credential-link", "https://demo:fake@example.test/"),
            SendOutcome::Sensitive,
        ),
    ] {
        insert_item(&a.pool, &item).await.unwrap();
        assert_eq!(
            a.send_with_filters(addr, &b, &item, &filters).await,
            expected
        );
    }
    assert!(timeout(Duration::from_millis(50), endpoint.accept())
        .await
        .is_err());
}

#[tokio::test]
async fn removal_waits_for_an_authorized_commit_to_finish() {
    let (a, b) = pair(true).await;
    let transaction = b.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let item = card("before-removal", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();

    let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.server, &endpoint));
    let mut stream = stream.unwrap();
    wire::write_request(&mut stream, TransferId::random().unwrap(), &item.content)
        .await
        .unwrap();
    wait_for(|| b.server.gate.try_write().is_err()).await;

    let server = b.server.clone();
    let peer = a.key.device_id().to_owned();
    let removal = tokio::spawn(async move { server.remove_peer(peer).await.unwrap() });
    tokio::task::yield_now().await;
    assert!(!removal.is_finished());

    transaction.rollback().await.unwrap();
    assert!(timeout(TEST_TIMEOUT, removal).await.unwrap().unwrap());
    // The writer cannot return until the transaction and its notification have completed.
    assert_eq!(b.cards().await.len(), 1);
    assert_eq!(b.refreshes.lock().unwrap().len(), 1);
    let _ = finish(handler).await;
    b.pool.close().await;
}
