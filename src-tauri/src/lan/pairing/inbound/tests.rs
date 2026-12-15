use std::future::pending;
use std::sync::Arc;

use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::task::{yield_now, JoinHandle};
use tokio::time::{self, timeout, Duration, Instant};
use tokio_rustls::LazyConfigAcceptor;

use super::super::controller::{Pairing, PairingState};
use super::super::session::{Comparison, Outcome, UserDecision};
use super::super::window::{PairingSocket, PairingWindow};
use super::*;
use crate::db::test_support::memory_pool;
use crate::db::DatabaseState;
use crate::lan::admission::Admission;
use crate::lan::authorization::Authorization;
use crate::lan::delivery::DeliveryEndpoint;
use crate::lan::discovery::memory::Memory;
use crate::lan::discovery::DiscoveryRun;
use crate::lan::identity::DeviceIdentity;
use crate::lan::interfaces::{is_local, Monitor, Snapshot};
use crate::lan::tls::tests::identity;
use crate::lan::wire::DeviceName;
use crate::settings::Clipboard;

const TEST_TIMEOUT: Duration = Duration::from_secs(8);

fn ip(host: usize) -> IpAddr {
    format!("192.0.2.{host}").parse().unwrap()
}

fn name(value: &str) -> DeviceName {
    DeviceName::try_from(value.to_owned()).unwrap()
}

/// The device whose window is open. Requests arrive over loopback as if from any address.
struct Responder {
    pairing: Pairing,
    admission: Admission,
    _discovery: DiscoveryRun,
    _monitor: Monitor,
    _dir: TempDir,
}

impl Responder {
    async fn open() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let key = identity().unwrap();
        let peers = Arc::new(Authorization::open(dir.path()).unwrap());
        let endpoint = Arc::new(
            DeliveryEndpoint::new(
                &key,
                peers.clone(),
                DatabaseState::new(memory_pool().await),
                Clipboard::default,
                |_| {},
            )
            .unwrap(),
        );
        let monitor = Monitor::start(|| Ok(Snapshot::default()));
        let discovery = DiscoveryRun::start(
            1,
            is_local,
            endpoint.clone(),
            peers.clone(),
            tokio::sync::watch::channel(()).0,
            Memory::default().factory(),
            monitor.subscribe(),
        );
        let pairing = Pairing::default();
        pairing.open(
            PairingWindow::open(&key, name("Synthetic Beta"), peers).unwrap(),
            discovery.routes.clone(),
            name("Synthetic Beta"),
            endpoint,
            1,
            Box::new(|_| {}),
        );
        Self {
            pairing,
            admission: Admission::default(),
            _discovery: discovery,
            _monitor: monitor,
            _dir: dir,
        }
    }

    /// Opens a connection that the responder sees as coming from `source`.
    async fn connect(&self, source: IpAddr) -> (TcpStream, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (server, _) = listener.accept().await.unwrap();
        let entry = self.admission.enter(source).unwrap();
        let pairing = self.pairing.clone();
        let task = tokio::spawn(async move {
            let acceptor = LazyConfigAcceptor::new(rustls::server::Acceptor::default(), server);
            if let Ok(hello) = acceptor.await {
                pairing.accept(hello, entry).await;
            }
        });
        (client, task)
    }

    async fn wait(&self, expected: impl Fn(&PairingState) -> bool) {
        timeout(TEST_TIMEOUT, async {
            while !expected(&self.pairing.snapshot()) {
                yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    fn is_open(&self) -> bool {
        matches!(self.pairing.snapshot(), PairingState::Open { .. })
    }
}

/// A real device that asks to pair from its own window.
struct Initiator {
    key: DeviceIdentity,
    dir: TempDir,
}

impl Initiator {
    fn new() -> Self {
        Self {
            key: identity().unwrap(),
            dir: tempfile::tempdir().unwrap(),
        }
    }

    async fn request(&self, client: TcpStream) -> Outcome {
        let peers = Arc::new(Authorization::open(self.dir.path()).unwrap());
        let mut window = PairingWindow::open(&self.key, name("Synthetic Alpha"), peers).unwrap();
        window
            .attempt(
                PairingSocket::Connect(client),
                |_: Comparison| std::future::ready(Some(UserDecision::Confirmed)),
                pending(),
            )
            .await
            .unwrap()
    }
}

/// Finishes TLS with a throwaway key, then sends nothing.
async fn stranger(client: TcpStream) -> io::Result<PairingConnection> {
    PairingTls::new(&identity().unwrap())
        .unwrap()
        .connect(client)
        .await
}

fn is_request(state: &PairingState) -> bool {
    matches!(state, PairingState::Request { .. })
}

#[tokio::test]
async fn junk_connections_leave_the_window_open_and_a_real_device_still_pairs() {
    let responder = Responder::open().await;
    for host in 1..=4 {
        let (client, task) = responder.connect(ip(host)).await;
        drop(stranger(client).await.unwrap());
        timeout(TEST_TIMEOUT, task).await.unwrap().unwrap();
        assert!(responder.is_open());
    }

    let device = Initiator::new();
    let (client, _task) = responder.connect(ip(200)).await;
    let user = async {
        responder.wait(is_request).await;
        responder.pairing.answer(true);
        responder
            .wait(|state| matches!(state, PairingState::Compare { attempt: 1, .. }))
            .await;
        responder.pairing.confirm(true);
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::join!(device.request(client), user)
    })
    .await
    .unwrap();

    assert!(matches!(outcome, Outcome::Paired(_)));
    // Trust is saved at this point; only the reachability check is left.
    responder
        .wait(|state| matches!(state, PairingState::Checking))
        .await;
}

#[tokio::test]
async fn stalled_strangers_do_not_hold_the_lane() {
    let responder = Responder::open().await;
    let mut stalled = Vec::new();
    for host in 1..=4 {
        let (client, task) = responder.connect(ip(host)).await;
        stalled.push((stranger(client).await.unwrap(), task));
    }

    let device = Initiator::new();
    let (client, _task) = responder.connect(ip(200)).await;
    let request = tokio::spawn(async move { device.request(client).await });
    responder.wait(is_request).await;
    assert!(stalled.iter().all(|(_, task)| !task.is_finished()));
    responder.pairing.answer(false);
    assert!(matches!(request.await.unwrap(), Outcome::Rejected));
}

#[tokio::test]
async fn a_declined_source_cannot_ask_again_but_others_can() {
    let responder = Responder::open().await;
    let (client, task) = responder.connect(ip(1)).await;
    let device = Initiator::new();
    let (outcome, ()) = tokio::join!(device.request(client), async {
        responder.wait(is_request).await;
        responder.pairing.answer(false);
    });
    assert!(matches!(outcome, Outcome::Rejected));
    timeout(TEST_TIMEOUT, task).await.unwrap().unwrap();
    assert!(responder.is_open());

    // A new key does not help: the source is what the window ignores.
    let (client, task) = responder.connect(ip(1)).await;
    assert!(stranger(client).await.is_err());
    timeout(TEST_TIMEOUT, task).await.unwrap().unwrap();
    assert!(responder.is_open());

    let (client, _task) = responder.connect(ip(2)).await;
    let other = tokio::spawn(async move { Initiator::new().request(client).await });
    responder.wait(is_request).await;
    other.abort();
}

#[tokio::test]
async fn an_unanswered_request_ends_and_leaves_the_window_open() {
    let responder = Responder::open().await;
    let (client, task) = responder.connect(ip(1)).await;
    let request = tokio::spawn(async move { Initiator::new().request(client).await });
    responder.wait(is_request).await;

    time::pause();
    let start = Instant::now();
    time::advance(Duration::from_secs(29)).await;
    yield_now().await;
    assert!(is_request(&responder.pairing.snapshot()));
    task.await.unwrap();
    assert!((29..=31).contains(&start.elapsed().as_secs()));
    time::resume();

    assert!(responder.is_open());
    assert!(matches!(
        timeout(TEST_TIMEOUT, request).await.unwrap().unwrap(),
        Outcome::Rejected
    ));
    let (client, _task) = responder.connect(ip(1)).await;
    assert!(stranger(client).await.is_err());
}

#[tokio::test]
async fn closing_the_window_ends_requests_that_have_not_reached_the_user() {
    let responder = Responder::open().await;
    let (client, task) = responder.connect(ip(1)).await;
    let _stalled = stranger(client).await.unwrap();
    assert!(!task.is_finished());

    let started = Instant::now();
    responder.pairing.cancel().await;
    timeout(TEST_TIMEOUT, task).await.unwrap().unwrap();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert!(matches!(responder.pairing.snapshot(), PairingState::Closed));
}

#[tokio::test]
async fn a_device_that_withdraws_its_request_can_ask_again() {
    let responder = Responder::open().await;
    for _ in 1..MAX_FAULTS {
        let (client, task) = responder.connect(ip(1)).await;
        let request = tokio::spawn(async move { Initiator::new().request(client).await });
        responder.wait(is_request).await;
        request.abort();
        timeout(TEST_TIMEOUT, task).await.unwrap().unwrap();
        assert!(matches!(
            responder.pairing.snapshot(),
            PairingState::Failed {
                attempts_left: 3,
                ..
            }
        ));
    }

    let (client, _task) = responder.connect(ip(1)).await;
    let request = tokio::spawn(async move { Initiator::new().request(client).await });
    responder.wait(is_request).await;
    request.abort();
}

#[test]
fn a_source_is_ignored_after_a_few_failures_or_one_refusal() {
    let faults = Faults::default();
    for _ in 0..MAX_FAULTS {
        assert!(!faults.ignores(ip(1)));
        faults.add(ip(1));
    }
    assert!(faults.ignores(ip(1)));

    faults.ignore(ip(2));
    assert!(faults.ignores(ip(2)));
    assert!(!faults.ignores(ip(3)));
}
