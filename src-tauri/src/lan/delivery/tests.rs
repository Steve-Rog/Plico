use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use chrono::Utc;
use serde_json::json;
use sqlx::SqlitePool;
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::super::client::{send_text, SendOutcome};
use super::super::MAX_CONNECTIONS;
use super::*;
use crate::clipboard::ClipboardUpdated;
use crate::db::apps::upsert_app;
use crate::db::items::{find_item_by_id, insert_item, query_items};
use crate::db::models::{
    ClipboardApp, ClipboardItem, ClipboardItemQuery, ClipboardKind, ClipboardSubKind,
};
use crate::db::test_support::{file_pool, memory_pool, remove_db_file};
use crate::db::DatabaseState;
use crate::lan::admission::{ADMISSION_TIMEOUT, MAX_HANDSHAKES};
use crate::lan::authorization::Authorization;
use crate::lan::discovery::Candidate;
use crate::lan::identity::DeviceIdentity;
use crate::lan::session::{MAX_PEER_BUSY_REPLIES, MAX_PEER_CONNECTIONS, RECEIPT_TTL};
use crate::lan::tls::tests::{connector_with_alpn, identity};
use crate::lan::tls::Recognition;
use crate::lan::PeerRecord;
use crate::settings::{Clipboard, Filters};

const TEST_TIMEOUT: Duration = Duration::from_secs(8);
const FIXTURE_TEXT: &str = "Synthetic clipboard text · 🧪 \nescaped \"\\ content";
const RECEIVE_OFF: Outcome = Outcome::Refused {
    reason: RefusalReason::ReceiveOff,
};

#[tokio::test]
async fn auto_send_refuses_a_stored_rich_card_with_different_plain_text() {
    let from = Device::new("From", false).await;
    let to = Device::new("To", false).await;
    from.trust(&to).await;
    let mut item = card("rich", "<p>Synthetic HTML</p>");
    item.sub_kind = Some(ClipboardSubKind::Html);
    item.search_text = Some("Stored plaintext".to_owned());
    insert_item(&from.pool, &item).await.unwrap();

    let outcome = super::super::client::send_candidates(
        &from.delivery,
        &item.id,
        to.key.device_id(),
        Vec::new(),
        None,
        Some(blake3::hash(b"A newer clipboard representation")),
    )
    .await;
    assert_eq!(outcome, SendOutcome::Cancelled);
}

struct Device {
    name: &'static str,
    key: DeviceIdentity,
    peers: Arc<Authorization>,
    settings: Arc<Mutex<Clipboard>>,
    pool: SqlitePool,
    db_file: Option<PathBuf>,
    delivery: Arc<DeliveryEndpoint>,
    refreshes: Arc<Mutex<Vec<ClipboardUpdated>>>,
    _temp: TempDir,
}

impl Device {
    async fn new(name: &'static str, file_db: bool) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let (pool, db_file) = if file_db {
            let (pool, path) = file_pool("lan-delivery").await;
            (pool, Some(path))
        } else {
            (memory_pool().await, None)
        };
        let peers = Arc::new(Authorization::open(temp.path()).unwrap());
        let key = identity().unwrap();
        let refreshes = Arc::new(Mutex::new(Vec::new()));
        let received = refreshes.clone();
        let settings = Arc::new(Mutex::new(Clipboard::default()));
        let current_settings = settings.clone();
        let delivery = Arc::new(
            DeliveryEndpoint::new(
                &key,
                peers.clone(),
                DatabaseState::new(pool.clone()),
                move || current_settings.lock().unwrap().clone(),
                move |refresh| received.lock().unwrap().push(refresh),
            )
            .unwrap(),
        );
        peers.set_enabled(true).await;

        Self {
            name,
            key,
            peers,
            settings,
            pool,
            db_file,
            delivery,
            refreshes,
            _temp: temp,
        }
    }

    async fn trust(&self, other: &Self) {
        let peer = PeerRecord::paired(*other.key.spki(), other.name.to_owned().try_into().unwrap());
        self.peers.save_peer(peer).await.unwrap();
    }

    async fn remove_file_pool(self) {
        let path = self.db_file.expect("expected a file-backed test database");
        remove_db_file(self.pool, &path).await;
    }

    async fn cards(&self) -> Vec<ClipboardItem> {
        query_items(&self.pool, &ClipboardItemQuery::default())
            .await
            .unwrap()
    }

    async fn connect(&self, addr: SocketAddr, other: &Self) -> io::Result<TlsStream<TcpStream>> {
        self.delivery
            .tls
            .connect(TcpStream::connect(addr).await?, other.key.spki())
            .await
    }

    async fn send(&self, addr: SocketAddr, other: &Self, card: &ClipboardItem) -> SendOutcome {
        send_text(&self.delivery, &card.id, other.key.device_id(), addr).await
    }

    async fn send_with_filters(
        &self,
        addr: SocketAddr,
        other: &Self,
        card: &ClipboardItem,
        filters: &Filters,
    ) -> SendOutcome {
        self.settings.lock().unwrap().filters = filters.clone();
        self.send(addr, other, card).await
    }
}

async fn pair(receiver_file_db: bool) -> (Device, Device) {
    let a = Device::new("Device A", false).await;
    let b = Device::new("Device B", receiver_file_db).await;
    a.trust(&b).await;
    b.trust(&a).await;
    (a, b)
}

async fn listener() -> TcpListener {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap()
}

/// An address no other connection of these tests comes from.
fn next_source() -> IpAddr {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let host = NEXT.fetch_add(1, Ordering::Relaxed);
    Ipv4Addr::from_bits(Ipv4Addr::new(198, 18, 0, 0).to_bits() + host).into()
}

async fn serve(
    delivery: &Arc<DeliveryEndpoint>,
    listener: &TcpListener,
) -> JoinHandle<Result<(), DeliveryError>> {
    serve_from(next_source(), delivery, listener).await
}

/// Serves the next loopback connection as if it came from `source`.
async fn serve_from(
    source: IpAddr,
    delivery: &Arc<DeliveryEndpoint>,
    listener: &TcpListener,
) -> JoinHandle<Result<(), DeliveryError>> {
    let delivery = delivery.clone();
    let entry = delivery.admit(source).expect("the handshake limits");
    let socket = timeout(TEST_TIMEOUT, listener.accept())
        .await
        .unwrap()
        .unwrap()
        .0;
    tokio::spawn(async move { delivery.dispatch(socket, entry, None).await })
}

async fn finish(task: JoinHandle<Result<(), DeliveryError>>) -> Result<(), DeliveryError> {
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
            serve(&receiver.delivery, &listener)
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
        serve(&receiver.delivery, &listener),
    );
    let mut stream = stream.unwrap();
    wire::write_request(&mut stream, id, text).await.unwrap();
    let reply: Reply = timeout(TEST_TIMEOUT, wire::read_frame(&mut stream))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reply.transfer_id, id);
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
            Some(sender.key.device_id().as_str())
        );
        assert_eq!(received.source_device_name.as_deref(), Some(sender.name));
        assert_eq!(received.use_count, 0);
        let refreshes = receiver.refreshes.lock().unwrap();
        assert_eq!(refreshes.len(), 1);
        assert!(refreshes[0].received);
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
        let (mut stream, session) = b
            .delivery
            .accept(listener.accept().await.unwrap().0)
            .await
            .unwrap();
        let header = wire::read_header(&mut stream).await.unwrap().unwrap();
        let first = b
            .delivery
            .receive(&mut stream, &session, header, true)
            .await
            .unwrap();
        assert_eq!(first.outcome, Outcome::Delivered);
        let bumped = find_item_by_id(&b.pool, &existing.id)
            .await
            .unwrap()
            .unwrap();
        assert!(bumped.updated_at > existing.updated_at);
        drop(stream);

        finish(serve(&b.delivery, &listener).await).await.unwrap();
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
    b.remove_file_pool().await;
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
    c.trust(&b).await;
    b.trust(&c).await;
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
    b.remove_file_pool().await;
}

#[tokio::test]
async fn whitespace_only_delivery_is_refused_and_the_receipt_keeps_that_outcome() {
    let (a, b) = pair(false).await;
    let id = TransferId::random().unwrap();
    let refused = Outcome::Refused {
        reason: RefusalReason::Empty,
    };
    assert_eq!(raw_request(&a, &b, id, " \t\n").await, refused);
    assert_eq!(raw_request(&a, &b, id, FIXTURE_TEXT).await, refused);
    assert!(b.cards().await.is_empty());
    assert!(b.refreshes.lock().unwrap().is_empty());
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
    b.remove_file_pool().await;
}

#[tokio::test]
async fn receiving_can_be_disabled_for_one_peer_or_for_lan() {
    let (a, b) = pair(false).await;
    let peer = a.key.device_id().to_owned();
    assert!(b
        .peers
        .set_receive_enabled(peer.clone(), false)
        .await
        .unwrap());
    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        RECEIVE_OFF
    );

    assert!(b.peers.set_receive_enabled(peer, true).await.unwrap());
    b.peers.set_enabled(false).await;
    let endpoint = listener().await;
    let (_, handler) = tokio::join!(
        a.connect(endpoint.local_addr().unwrap(), &b),
        serve(&b.delivery, &endpoint),
    );
    assert!(matches!(finish(handler).await, Err(DeliveryError::Revoked)));
    assert!(b.cards().await.is_empty());
}

#[tokio::test]
async fn removal_or_lan_disable_ends_a_connection_with_a_partial_body() {
    for remove in [true, false] {
        let (a, b) = pair(false).await;
        let listener = listener().await;
        let (stream, handler) = tokio::join!(
            a.connect(listener.local_addr().unwrap(), &b),
            serve(&b.delivery, &listener),
        );
        let mut stream = stream.unwrap();
        let header = header_json(TransferId::random().unwrap(), 100);
        wire::write_frame(&mut stream, &header).await.unwrap();
        stream.write_all(b"partial body").await.unwrap();
        stream.flush().await.unwrap();

        wait_for(|| b.delivery.connections.available_permits() < MAX_CONNECTIONS).await;
        if remove {
            assert!(b
                .peers
                .remove_peer(a.key.device_id().to_owned())
                .await
                .unwrap());
            assert!(b.peers.find(a.key.device_id()).is_none());
        } else {
            b.peers.set_enabled(false).await;
        }

        assert!(matches!(finish(handler).await, Err(DeliveryError::Revoked)));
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
        .peers
        .remove_peer(a.key.device_id().to_owned())
        .await
        .unwrap());
    let item = card("unknown-sender", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let (outcome, handler) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &item), serve(&b.delivery, &endpoint))
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::NotPaired);
    assert!(finish(handler).await.is_err());

    b.trust(&a).await;
    let pairing = connector_with_alpn(&a.delivery.tls, b"plico-pair/1");
    let (outcome, handler) = tokio::join!(
        async {
            let name = rustls::pki_types::ServerName::from(Ipv4Addr::LOCALHOST);
            pairing
                .connect(name, TcpStream::connect(address).await.unwrap())
                .await
        },
        serve(&b.delivery, &endpoint),
    );
    assert!(outcome.is_err());
    assert!(finish(handler).await.is_err());
    assert!(b.cards().await.is_empty());
}

fn header_json(id: TransferId, len: u64) -> serde_json::Value {
    json!({ "transfer_id": id, "kind": "text", "len": len })
}

#[tokio::test]
async fn rejects_unbounded_or_malformed_requests() {
    let (a, b) = pair(false).await;
    let id = TransferId::random().unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let mut extra = header_json(id, 1);
    extra["extra"] = json!(true);
    let mut legacy_version = header_json(id, 1);
    legacy_version["v"] = json!(1);

    for (header, bytes, expected) in [
        (None, &[][..], None),
        (Some(extra), &[][..], None),
        (Some(header_json(id, 1)), &[0xff][..], None),
        (Some(legacy_version), &[][..], None),
        (
            Some(header_json(id, MAX_TEXT_BYTES + 1)),
            &[][..],
            Some(Outcome::Refused {
                reason: RefusalReason::TooLarge,
            }),
        ),
    ] {
        let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.delivery, &endpoint));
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

        let reply: Result<Reply, DeliveryError> =
            timeout(TEST_TIMEOUT, wire::read_frame(&mut stream))
                .await
                .unwrap();
        if let Some(outcome) = expected {
            let reply = reply.unwrap();
            assert_eq!(reply.outcome, outcome);
            assert_eq!(reply.transfer_id, id);
            finish(handler).await.unwrap();
        } else {
            assert!(reply.is_err());
            assert!(matches!(
                finish(handler).await,
                Err(DeliveryError::Protocol)
            ));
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
    let session = b
        .peers
        .start_receive(a.key.device_id().clone(), b.peers.subscribe())
        .await
        .unwrap();
    {
        let mut traffic = session.traffic();
        while traffic.admit() {}
    }

    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        Outcome::Busy
    );
    assert_eq!(
        raw_request(&a, &b, first, FIXTURE_TEXT).await,
        Outcome::Delivered
    );
    assert_eq!(b.refreshes.lock().unwrap().len(), 1);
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
    let c = Device::new("Device C", false).await;
    c.trust(&b).await;
    b.trust(&c).await;
    let d = Device::new("Device D", false).await;
    d.trust(&b).await;
    b.trust(&d).await;

    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let mut clients = Vec::new();
    let mut handlers = Vec::new();

    for peer in [&a, &c] {
        for _ in 0..MAX_PEER_CONNECTIONS {
            let (stream, handler) =
                tokio::join!(peer.connect(address, &b), serve(&b.delivery, &endpoint));
            clients.push(stream.unwrap());
            handlers.push(handler);
        }
        let session = b
            .peers
            .start_receive(peer.key.device_id().clone(), b.peers.subscribe())
            .await
            .unwrap();
        wait_for(|| session.transfers.connections.available_permits() == 0).await;

        let item = card("peer-cap", FIXTURE_TEXT);
        insert_item(&peer.pool, &item).await.unwrap();
        assert_eq!(exchange(peer, &b, &item).await, SendOutcome::Busy);
    }
    assert_eq!(b.delivery.connections.available_permits(), 0);

    let session = b
        .peers
        .start_receive(a.key.device_id().clone(), b.peers.subscribe())
        .await
        .unwrap();
    for _ in 0..MAX_PEER_BUSY_REPLIES {
        let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.delivery, &endpoint));
        clients.push(stream.unwrap());
        handlers.push(handler);
    }
    wait_for(|| session.transfers.busy_replies.available_permits() == 0).await;
    let (_, excess) = tokio::join!(a.connect(address, &b), serve(&b.delivery, &endpoint));
    assert!(matches!(
        finish(excess).await,
        Err(DeliveryError::AtCapacity)
    ));

    let item = card("global-cap", FIXTURE_TEXT);
    insert_item(&d.pool, &item).await.unwrap();
    assert_eq!(exchange(&d, &b, &item).await, SendOutcome::Busy);
    assert!(b.cards().await.is_empty());

    let mut pending = Vec::new();
    wait_for(|| b.delivery.admission.is_empty()).await;
    while b.delivery.admit(next_source()).is_some() {
        assert!(pending.len() < MAX_HANDSHAKES);
        pending.push(TcpStream::connect(address).await.unwrap());
        handlers.push(serve(&b.delivery, &endpoint).await);
    }
    assert!(!pending.is_empty());

    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
    b.peers.set_enabled(false).await;
    for handler in handlers {
        assert!(matches!(finish(handler).await, Err(DeliveryError::Revoked)));
    }
    drop((pending, clients));
}

#[tokio::test]
async fn silent_socket_hits_the_client_hello_deadline() {
    let b = Device::new("Receiver", false).await;
    let endpoint = listener().await;
    let _stall = TcpStream::connect(endpoint.local_addr().unwrap())
        .await
        .unwrap();
    let handler = serve(&b.delivery, &endpoint).await;

    tokio::time::pause();
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
    tokio::time::advance(CLIENT_HELLO_TIMEOUT - Duration::from_millis(1)).await;
    assert!(!handler.is_finished());
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(matches!(
        handler.await.unwrap(),
        Err(DeliveryError::Timeout(Stage::ClientHello))
    ));
    assert!(b.delivery.admission.is_empty());
}

#[tokio::test]
async fn a_paired_device_gets_in_while_strangers_fill_their_share() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let (inbound, outbound) = (next_source(), IpAddr::from(Ipv4Addr::LOCALHOST));
    let (stream, handler) = tokio::join!(
        a.connect(address, &b),
        serve_from(inbound, &b.delivery, &endpoint)
    );
    stream.unwrap().shutdown().await.unwrap();
    finish(handler).await.unwrap();

    // Finding a device proves its address too, before it has ever connected here.
    let found = listener().await;
    let (recognition, _handler) = tokio::join!(
        b.delivery
            .identify(found.local_addr().unwrap(), None, None, false),
        serve(&a.delivery, &found)
    );
    assert!(matches!(recognition, Some(Recognition::Mutual(_))));

    let strangers: Vec<_> = std::iter::from_fn(|| b.delivery.admit(next_source())).collect();
    assert!(!strangers.is_empty());
    assert!(b.delivery.admit(inbound).is_some());
    assert!(b.delivery.admit(outbound).is_some());
}

/// Captures the first flight a delivery client sends, without completing its handshake.
async fn client_hello(sender: &Device) -> Vec<u8> {
    let (client, mut server) = tokio::io::duplex(64 * 1024);
    let connector = connector_with_alpn(&sender.delivery.tls, DELIVERY_ALPN);
    let name = rustls::pki_types::ServerName::from(std::net::IpAddr::from(Ipv4Addr::LOCALHOST));
    let handshake = tokio::spawn(async move { connector.connect(name, client).await });
    let mut hello = vec![0; 64 * 1024];
    let len = timeout(TEST_TIMEOUT, server.read(&mut hello))
        .await
        .unwrap()
        .unwrap();
    handshake.abort();
    hello.truncate(len);
    hello
}

#[tokio::test]
async fn stalled_handshake_after_client_hello_hits_its_deadline() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let mut stall = TcpStream::connect(endpoint.local_addr().unwrap())
        .await
        .unwrap();
    stall.write_all(&client_hello(&a).await).await.unwrap();
    let handler = serve(&b.delivery, &endpoint).await;

    // The server answers the ClientHello once it has read it; the client then never finishes.
    let mut flight = [0; 1];
    timeout(TEST_TIMEOUT, stall.read_exact(&mut flight))
        .await
        .unwrap()
        .unwrap();
    tokio::time::pause();
    tokio::time::advance(ADMISSION_TIMEOUT).await;
    assert!(matches!(
        handler.await.unwrap(),
        Err(DeliveryError::Timeout(Stage::Handshake))
    ));
    assert!(b.delivery.admission.is_empty());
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
    let huge_text = "é".repeat(MAX_TEXT_BYTES as usize / 2 + 1);
    let huge_whitespace = " ".repeat(MAX_TEXT_BYTES as usize + 1);

    for (item, expected) in [
        (
            ClipboardItem {
                is_sensitive: true,
                ..card("masked", FIXTURE_TEXT)
            },
            SendOutcome::Protected,
        ),
        (
            ClipboardItem {
                source_app_id: Some(source.id),
                platform: source.platform,
                ..card("excluded", FIXTURE_TEXT)
            },
            SendOutcome::Protected,
        ),
        (card("oversize", &huge_text), SendOutcome::TooLarge),
        (
            card("oversize-whitespace", &huge_whitespace),
            SendOutcome::TooLarge,
        ),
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
async fn secrets_travel_only_when_both_devices_allow_them() {
    let (a, b) = pair(false).await;
    let secret = ClipboardItem {
        is_sensitive: true,
        ..card("secret", "-----BEGIN PRIVATE KEY-----")
    };
    insert_item(&a.pool, &secret).await.unwrap();
    let refused = SendOutcome::Refused {
        reason: RefusalReason::Secret,
    };

    a.peers.set_sensitive(true).await;
    assert_eq!(exchange(&a, &b, &secret).await, refused);

    b.peers.set_sensitive(true).await;
    b.settings.lock().unwrap().sensitive.collect_secrets = false;
    assert_eq!(exchange(&a, &b, &secret).await, refused);
    assert!(b.cards().await.is_empty());

    b.settings.lock().unwrap().sensitive.collect_secrets = true;
    assert_eq!(exchange(&a, &b, &secret).await, SendOutcome::Delivered);
    let received = b.cards().await;
    assert_eq!(received.len(), 1);
    assert!(received[0].is_sensitive);
    assert_eq!(received[0].source_device_name.as_deref(), Some(a.name));
}

#[tokio::test]
async fn turning_secrets_off_stops_a_send_that_is_still_connecting() {
    let (a, b) = pair(false).await;
    a.peers.set_sensitive(true).await;
    b.peers.set_sensitive(true).await;
    let secret = card("secret", "-----BEGIN PRIVATE KEY-----");
    insert_item(&a.pool, &secret).await.unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();

    // The sender has passed its first check once it connects, and waits for the handshake.
    let (outcome, _) = tokio::join!(a.send(address, &b, &secret), async {
        let socket = endpoint.accept().await.unwrap().0;
        a.peers.set_sensitive(false).await;
        let entry = b.delivery.admit(next_source()).unwrap();
        b.delivery.dispatch(socket, entry, None).await
    });

    assert_eq!(outcome, SendOutcome::Sensitive);
    assert!(b.cards().await.is_empty());
}

#[tokio::test]
async fn protected_cards_stay_even_when_secrets_are_allowed() {
    let (a, b) = pair(false).await;
    a.peers.set_sensitive(true).await;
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
        excluded_app_ids: vec![source.id.clone()],
    };
    let endpoint = listener().await;
    let addr = endpoint.local_addr().unwrap();

    for item in [
        ClipboardItem {
            is_sensitive: true,
            ..card("marked", FIXTURE_TEXT)
        },
        ClipboardItem {
            source_app_id: Some(source.id.clone()),
            platform: source.platform,
            ..card("excluded", "-----BEGIN PRIVATE KEY-----")
        },
    ] {
        insert_item(&a.pool, &item).await.unwrap();
        assert_eq!(
            a.send_with_filters(addr, &b, &item, &filters).await,
            SendOutcome::Protected
        );
    }
}

#[tokio::test]
async fn removal_waits_for_an_authorized_commit_to_finish() {
    let (a, b) = pair(true).await;
    let transaction = b.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let item = card("before-removal", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();

    let (stream, handler) = tokio::join!(a.connect(address, &b), serve(&b.delivery, &endpoint));
    let mut stream = stream.unwrap();
    wire::write_request(&mut stream, TransferId::random().unwrap(), &item.content)
        .await
        .unwrap();
    wait_for(|| b.peers.gate.try_write().is_err()).await;

    let authorization = b.peers.clone();
    let peer = a.key.device_id().to_owned();
    let removal = tokio::spawn(async move { authorization.remove_peer(peer).await.unwrap() });
    tokio::task::yield_now().await;
    assert!(!removal.is_finished());

    transaction.rollback().await.unwrap();
    assert!(timeout(TEST_TIMEOUT, removal).await.unwrap().unwrap());
    // The writer cannot return until the transaction and its notification have completed.
    assert_eq!(b.cards().await.len(), 1);
    assert_eq!(b.refreshes.lock().unwrap().len(), 1);
    let _ = finish(handler).await;
    b.remove_file_pool().await;
}

#[tokio::test]
async fn receiver_uses_capture_settings_changed_after_startup() {
    let (a, b) = pair(false).await;
    b.settings.lock().unwrap().capture.text = false;
    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        RECEIVE_OFF,
    );
    assert!(b.cards().await.is_empty());

    b.settings.lock().unwrap().capture.text = true;
    assert_eq!(
        raw_request(&a, &b, TransferId::random().unwrap(), FIXTURE_TEXT).await,
        Outcome::Delivered,
    );
}

#[tokio::test]
async fn removal_cancels_a_fully_read_transfer_waiting_to_commit() {
    use std::future::{poll_fn, Future};
    use std::task::Poll;

    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let (sender, accepted) = tokio::join!(a.connect(address, &b), async {
        b.delivery.accept(endpoint.accept().await.unwrap().0).await
    });
    let mut sender = sender.unwrap();
    let (mut stream, session) = accepted.unwrap();
    let serial = session.transfers.commit.lock().await;
    let id = TransferId::random().unwrap();
    wire::write_request(&mut sender, id, FIXTURE_TEXT)
        .await
        .unwrap();

    let header: Header = wire::read_frame(&mut stream).await.unwrap();
    let text = wire::read_text(&mut stream, header.len).await.unwrap();
    let commit = b
        .delivery
        .commit(&session, header.transfer_id, Incoming::Text(text));
    tokio::pin!(commit);
    assert!(poll_fn(|cx| Poll::Ready(commit.as_mut().poll(cx).is_pending())).await);

    assert!(b
        .peers
        .remove_peer(a.key.device_id().clone())
        .await
        .unwrap());
    assert!(matches!(
        timeout(TEST_TIMEOUT, commit).await.unwrap(),
        Err(DeliveryError::Revoked)
    ));
    drop(serial);
    assert!(b.cards().await.is_empty());
}

#[tokio::test]
async fn sender_reports_offline_when_connect_is_refused() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    drop(endpoint);
    let item = card("offline", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();

    assert_eq!(
        timeout(TEST_TIMEOUT, a.send(address, &b, &item))
            .await
            .unwrap(),
        SendOutcome::Offline,
    );
}

#[tokio::test]
async fn sender_maps_wrong_alpn_to_incompatible() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let item = card("wrong-alpn", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let acceptor = crate::lan::tls::tests::acceptor_with_alpn(&b.delivery.tls, b"plico-pair/1");

    let receive = async {
        let (io, _) = endpoint.accept().await.unwrap();
        assert!(acceptor.accept(io).await.is_err());
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &item), receive)
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::Incompatible);
}

#[tokio::test]
async fn dispatcher_alerts_a_client_with_an_unsupported_delivery_version() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let addr = endpoint.local_addr().unwrap();
    let socket = TcpStream::connect(addr).await.unwrap();
    let connector = connector_with_alpn(&a.delivery.tls, b"plico-lan/2");

    let (result, handler) = tokio::join!(
        connector.connect(rustls::pki_types::ServerName::from(addr.ip()), socket),
        serve(&b.delivery, &endpoint),
    );
    let error = DeliveryError::from(result.err().unwrap());
    assert!(matches!(
        error,
        DeliveryError::Tls(rustls::Error::AlertReceived(
            rustls::AlertDescription::NoApplicationProtocol
        ))
    ));
    assert!(matches!(
        finish(handler).await,
        Err(DeliveryError::Tls(rustls::Error::NoApplicationProtocol))
    ));
}

#[tokio::test]
async fn two_dropped_replies_return_unconfirmed_with_one_history_write() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let item = card("no-ack", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();

    let receive = async {
        let mut ids = Vec::new();
        for _ in 0..2 {
            let (io, _) = endpoint.accept().await.unwrap();
            let (mut stream, session) = b.delivery.accept(io).await.unwrap();
            let header = wire::read_header(&mut stream).await.unwrap().unwrap();
            let reply = b
                .delivery
                .receive(&mut stream, &session, header, true)
                .await
                .unwrap();
            assert_eq!(reply.outcome, Outcome::Delivered);
            ids.push(reply.transfer_id);
        }
        assert_eq!(ids[0], ids[1]);
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &item), receive)
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::Unconfirmed);
    assert_eq!(b.refreshes.lock().unwrap().len(), 1);
    assert_eq!(b.cards().await.len(), 1);
}

#[tokio::test]
async fn reply_timeout_returns_unconfirmed_without_retrying() {
    use super::super::client::REPLY_TIMEOUT;

    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let item = card("reply-timeout", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let (done, finished) = tokio::sync::oneshot::channel();

    let send = async {
        let outcome = a.send(address, &b, &item).await;
        done.send(()).unwrap();
        outcome
    };
    let receive = async {
        let (io, _) = timeout(TEST_TIMEOUT, endpoint.accept())
            .await
            .unwrap()
            .unwrap();
        let (mut stream, session) = b.delivery.accept(io).await.unwrap();
        let header = wire::read_header(&mut stream).await.unwrap().unwrap();
        b.delivery
            .receive(&mut stream, &session, header, true)
            .await
            .unwrap();

        // Keep the first socket open while the deadline expires. A retry would leave the sender
        // waiting for another handshake and fail this shorter wait.
        tokio::time::pause();
        tokio::time::advance(REPLY_TIMEOUT).await;
        timeout(Duration::from_secs(1), finished)
            .await
            .unwrap()
            .unwrap();
        tokio::time::resume();
        assert!(timeout(Duration::from_millis(50), endpoint.accept())
            .await
            .is_err());
        drop(stream);
    };
    let (outcome, ()) = tokio::join!(send, receive);
    assert_eq!(outcome, SendOutcome::Unconfirmed);
}

#[tokio::test]
async fn outbound_revocation_after_tls_prevents_writing_the_request() {
    use std::future::{poll_fn, Future};
    use std::task::Poll;

    let (a, b) = pair(false).await;
    let item = card("cancel-before-body", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();

    for remove in [false, true] {
        let endpoint = listener().await;
        let address = endpoint.local_addr().unwrap();
        let receive = async {
            let (io, _) = endpoint.accept().await.unwrap();
            let writer = a.peers.gate.write().await;
            let revoke = async {
                if remove {
                    assert!(a
                        .peers
                        .remove_peer(b.key.device_id().clone())
                        .await
                        .unwrap());
                } else {
                    a.peers.set_enabled(false).await;
                }
            };
            tokio::pin!(revoke);
            assert!(poll_fn(|cx| Poll::Ready(revoke.as_mut().poll(cx).is_pending())).await);

            let (mut stream, _) = b.delivery.accept(io).await.unwrap();
            drop(writer);
            revoke.await;
            assert!(wire::read_frame::<Header>(&mut stream).await.is_err());
            assert!(timeout(Duration::from_millis(50), endpoint.accept())
                .await
                .is_err());
        };
        let (outcome, ()) = timeout(TEST_TIMEOUT, async {
            tokio::join!(a.send(address, &b, &item), receive)
        })
        .await
        .unwrap();
        assert_eq!(outcome, SendOutcome::Cancelled);
        a.peers.set_enabled(true).await;
    }
}

#[tokio::test]
async fn outbound_revocation_while_waiting_for_a_reply_stops_the_retry() {
    let (a, b) = pair(false).await;
    let endpoint = listener().await;
    let address = endpoint.local_addr().unwrap();
    let item = card("cancel-after-body", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();

    let receive = async {
        let (io, _) = endpoint.accept().await.unwrap();
        let (mut stream, session) = b.delivery.accept(io).await.unwrap();
        let header = wire::read_header(&mut stream).await.unwrap().unwrap();
        assert_eq!(
            b.delivery
                .receive(&mut stream, &session, header, true)
                .await
                .unwrap()
                .outcome,
            Outcome::Delivered,
        );
        assert!(a
            .peers
            .remove_peer(b.key.device_id().clone())
            .await
            .unwrap());
        assert!(wire::read_frame::<Header>(&mut stream).await.is_err());
        assert!(timeout(Duration::from_millis(50), endpoint.accept())
            .await
            .is_err());
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(address, &b, &item), receive)
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::Unconfirmed);
}

#[tokio::test]
async fn wrong_pinned_host_skips_to_the_next_candidate_without_delivering() {
    let (a, b) = pair(false).await;
    let c = Device::new("Other", false).await;
    a.trust(&c).await;
    c.trust(&a).await;
    let wrong = listener().await;
    let right = listener().await;
    let item = card("fallback", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let incompatible = listener().await;
    let acceptor = crate::lan::tls::tests::acceptor_with_alpn(&c.delivery.tls, b"plico-pair/1");
    let addresses = vec![
        incompatible.local_addr().unwrap(),
        wrong.local_addr().unwrap(),
        right.local_addr().unwrap(),
    ];
    let (result, (), other, recipient) = tokio::join!(
        super::super::client::send_candidates(
            &a.delivery,
            &item.id,
            b.key.device_id(),
            addresses
                .into_iter()
                .map(|address| Candidate {
                    address,
                    known: false
                })
                .collect(),
            None,
            None
        ),
        async {
            let (io, _) = incompatible.accept().await.unwrap();
            assert!(acceptor.accept(io).await.is_err());
        },
        serve(&c.delivery, &wrong),
        serve(&b.delivery, &right)
    );
    assert_eq!(result, SendOutcome::Delivered);
    assert!(finish(other).await.is_err());
    finish(recipient).await.unwrap();
    assert!(c.cards().await.is_empty());
    assert_eq!(b.cards().await.len(), 1);
}

#[tokio::test]
async fn pre_handshake_drop_is_retryable_and_offline() {
    let (a, b) = pair(false).await;
    let socket = listener().await;
    let item = card("early-drop", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let (result, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(a.send(socket.local_addr().unwrap(), &b, &item), async {
            for _ in 0..2 {
                drop(socket.accept().await.unwrap());
            }
        })
    })
    .await
    .unwrap();
    assert_eq!(result, SendOutcome::Offline);
}

#[tokio::test]
async fn unknown_incompatible_host_then_offline_does_not_blame_the_peer() {
    let (a, b) = pair(false).await;
    let item = card("unknown-alert", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let incompatible = listener().await;
    let dropped = listener().await;
    let acceptor = crate::lan::tls::tests::acceptor_with_alpn(&b.delivery.tls, b"plico-pair/1");
    let candidates = [&incompatible, &dropped]
        .map(|socket| Candidate {
            address: socket.local_addr().unwrap(),
            known: false,
        })
        .to_vec();
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(
            super::super::client::send_candidates(
                &a.delivery,
                &item.id,
                b.key.device_id(),
                candidates,
                None,
                None
            ),
            async {
                let (io, _) = incompatible.accept().await.unwrap();
                assert!(acceptor.accept(io).await.is_err());
                drop(dropped.accept().await.unwrap());
            }
        )
    })
    .await
    .unwrap();
    assert_eq!(outcome, SendOutcome::Offline);
}

#[tokio::test]
async fn send_deadline_spans_candidates_and_preserves_a_possible_delivery() {
    let (a, b) = pair(false).await;
    let item = card("overall-timeout", FIXTURE_TEXT);
    insert_item(&a.pool, &item).await.unwrap();
    let stale = listener().await;
    let live = listener().await;
    let candidates = [&stale, &live]
        .map(|socket| Candidate {
            address: socket.local_addr().unwrap(),
            known: false,
        })
        .to_vec();
    let (done, finished) = tokio::sync::oneshot::channel();
    let send = async {
        let result = super::super::client::send_candidates(
            &a.delivery,
            &item.id,
            b.key.device_id(),
            candidates,
            None,
            None,
        )
        .await;
        done.send(()).unwrap();
        result
    };
    let receive = async {
        let (mut socket, _) = stale.accept().await.unwrap();
        socket.read_exact(&mut [0]).await.unwrap();
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(8)).await;
        tokio::time::resume();
        drop(socket);

        let (io, _) = timeout(TEST_TIMEOUT, live.accept()).await.unwrap().unwrap();
        let (mut stream, _session) = b.delivery.accept(io).await.unwrap();
        wire::read_header(&mut stream).await.unwrap().unwrap();
        // The overall budget expires before the 15-second reply timeout.
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(13)).await;
        timeout(Duration::from_secs(1), finished)
            .await
            .unwrap()
            .unwrap();
        tokio::time::resume();
    };
    let (result, ()) = tokio::join!(send, receive);
    assert_eq!(result, SendOutcome::Unconfirmed);
}
