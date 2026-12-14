//! One dual-stack listener with a local-interface check ahead of delivery TLS.

use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

use super::delivery::{DeliveryEndpoint, MAX_SOCKET_TASKS};
use super::interfaces::{LocalPeer, Snapshots};
use super::pairing::Pairing;
use crate::core::sync::LockExt;

const ACCEPT_RETRY: Duration = Duration::from_millis(100);
const BACKLOG: i32 = 32;
/// Open sockets one source address may hold, so a single host cannot take every TLS slot.
const MAX_SOURCE_SOCKETS: usize = 2;

/// The running accept loop and its socket tasks.
pub(super) struct Listener {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
    port: u16,
}

impl Listener {
    /// Binds one ephemeral TCP port on IPv4 and IPv6 with the same socket.
    pub(super) fn bind(previous: Option<u16>) -> io::Result<(TcpListener, u16)> {
        let (socket, port) = Self::bind_ephemeral()?;
        if Some(port) == previous {
            // Keep the first socket bound until the OS chooses a different port.
            return Self::bind_ephemeral();
        }
        Ok((socket, port))
    }

    fn bind_ephemeral() -> io::Result<(TcpListener, u16)> {
        let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
        socket.set_only_v6(false)?;
        socket.set_nonblocking(true)?;
        socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)).into())?;
        socket.listen(BACKLOG)?;
        let socket = TcpListener::from_std(socket.into())?;
        let port = socket.local_addr()?.port();
        Ok((socket, port))
    }

    /// Takes ownership of the listener and every accepted socket until cancellation.
    pub(super) fn start(
        socket: TcpListener,
        port: u16,
        endpoint: Arc<DeliveryEndpoint>,
        local: LocalPeer,
        interfaces: Snapshots,
        pairing: Pairing,
    ) -> Self {
        let (stop, signal) = watch::channel(false);
        let task = tokio::spawn(serve(socket, endpoint, local, interfaces, signal, pairing));
        Self { stop, task, port }
    }

    /// Closes the socket and joins every in-flight transport task.
    pub(super) async fn stop(mut self) {
        self.stop.send_replace(true);
        let _ = (&mut self.task).await;
    }

    /// Whether the accept loop is still alive; it ends only on stop or abort.
    pub(super) fn is_running(&self) -> bool {
        !self.task.is_finished()
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Counts open sockets per canonical source address.
#[derive(Clone, Default)]
struct SourceSockets(Arc<Mutex<HashMap<IpAddr, usize>>>);

/// One counted socket, released when its task ends or is aborted.
struct SourceSlot {
    sockets: SourceSockets,
    ip: IpAddr,
}

impl SourceSockets {
    fn acquire(&self, ip: IpAddr) -> Option<SourceSlot> {
        let mut open = self.0.lock_or_recover();
        let count = open.entry(ip).or_default();
        if *count >= MAX_SOURCE_SOCKETS {
            return None;
        }
        *count += 1;
        Some(SourceSlot {
            sockets: self.clone(),
            ip,
        })
    }
}

impl Drop for SourceSlot {
    fn drop(&mut self) {
        let mut open = self.sockets.0.lock_or_recover();
        if let Some(count) = open.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.ip);
            }
        }
    }
}

async fn serve(
    socket: TcpListener,
    endpoint: Arc<DeliveryEndpoint>,
    local: LocalPeer,
    interfaces: Snapshots,
    mut stop: watch::Receiver<bool>,
    pairing: Pairing,
) {
    let mut sockets = JoinSet::new();
    tokio::select! {
        biased;
        _ = stop.changed() => {}
        () = accept(&socket, endpoint, local, interfaces, &mut sockets, pairing) => {}
    }
    drop(socket);
    sockets.shutdown().await;
}

/// Admits sockets against the latest shared interface snapshot.
async fn accept(
    socket: &TcpListener,
    endpoint: Arc<DeliveryEndpoint>,
    local: LocalPeer,
    interfaces: Snapshots,
    sockets: &mut JoinSet<()>,
    pairing: Pairing,
) {
    let sources = SourceSockets::default();
    loop {
        let (stream, remote) = tokio::select! {
            biased;
            _ = sockets.join_next(), if !sockets.is_empty() => continue,
            result = socket.accept() => match result {
                Ok(pair) => pair,
                Err(error) => {
                    log::debug!("LAN accept failed: {:?}", error.kind());
                    tokio::time::sleep(ACCEPT_RETRY).await;
                    continue;
                }
            },
        };

        if sockets.len() >= MAX_SOCKET_TASKS {
            continue;
        }
        let ip = remote.ip().to_canonical();
        if !interfaces
            .borrow()
            .as_ref()
            .is_some_and(|snapshot| local(remote, &snapshot.interfaces))
        {
            log::debug!("LAN dropped a connection outside eligible local subnets");
            continue;
        }
        let Some(slot) = sources.acquire(ip) else {
            log::debug!("LAN dropped a connection over the per-source limit");
            continue;
        };

        let endpoint = endpoint.clone();
        let pairing = pairing.clone();
        sockets.spawn(async move {
            let _slot = slot;
            if let Err(error) = endpoint.dispatch(stream, Some(&pairing)).await {
                log::debug!("LAN inbound connection ended: {error}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddrV6};

    use crate::lan::interfaces::{is_local, Snapshot};
    use if_addrs::{IfAddr, IfOperStatus, Ifv4Addr, Ifv6Addr, Interface};

    use super::*;

    fn interface(addr: IfAddr) -> Interface {
        Interface {
            name: "test".into(),
            #[cfg(target_os = "windows")]
            adapter_name: "Synthetic interface".into(),
            index: Some(1),
            oper_status: IfOperStatus::Up,
            is_p2p: false,
            addr,
        }
    }

    fn v4(address: [u8; 4], netmask: [u8; 4], prefixlen: u8) -> Interface {
        interface(IfAddr::V4(Ifv4Addr {
            ip: Ipv4Addr::from(address),
            netmask: Ipv4Addr::from(netmask),
            prefixlen,
            broadcast: None,
        }))
    }

    fn v6(address: &str, netmask: &str, prefixlen: u8) -> Interface {
        interface(IfAddr::V6(Ifv6Addr {
            ip: address.parse().unwrap(),
            netmask: netmask.parse().unwrap(),
            prefixlen,
            broadcast: None,
        }))
    }

    fn ip(value: &str) -> IpAddr {
        value.parse().unwrap()
    }

    fn remote(value: &str) -> SocketAddr {
        SocketAddr::new(ip(value), 1234)
    }

    #[test]
    fn only_eligible_unicast_subnets_pass() {
        let mut interface = v4([192, 0, 2, 1], [255, 255, 255, 0], 24);
        let local = remote("192.0.2.230");
        assert!(is_local(local, std::slice::from_ref(&interface)));
        for address in [
            "198.51.100.1",
            "192.0.2.255",
            "192.0.2.0",
            "127.0.0.1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_local(remote(address), std::slice::from_ref(&interface)));
        }

        interface.oper_status = IfOperStatus::Down;
        assert!(!is_local(local, std::slice::from_ref(&interface)));
        interface.oper_status = IfOperStatus::Up;
        interface.is_p2p = true;
        assert!(!is_local(local, std::slice::from_ref(&interface)));
        interface.is_p2p = false;
        interface.name = "utun3".into();
        assert!(!is_local(local, &[interface]));
    }

    #[test]
    fn ipv6_link_local_requires_a_matching_eligible_scope() {
        let mut interface = v6("fe80::1", "ffff:ffff:ffff:ffff::", 64);
        let scoped =
            |id| SocketAddr::V6(SocketAddrV6::new("fe80::123".parse().unwrap(), 1234, 0, id));
        assert!(is_local(scoped(1), std::slice::from_ref(&interface)));
        assert!(!is_local(scoped(2), std::slice::from_ref(&interface)));
        assert!(!is_local(scoped(0), std::slice::from_ref(&interface)));
        interface.is_p2p = true;
        assert!(!is_local(scoped(1), &[interface]));
    }

    #[test]
    fn mapped_ipv4_is_checked_as_ipv4() {
        let interfaces = [v4([192, 0, 2, 1], [255, 255, 255, 0], 24)];
        assert!(is_local(remote("::ffff:192.0.2.230"), &interfaces));
        assert!(!is_local(remote("::ffff:198.51.100.1"), &interfaces));
    }

    #[test]
    fn ipv6_prefix_matches_only_its_subnet() {
        let interfaces = [v6("2001:db8::1", "ffff:ffff:ffff:ffff::", 64)];
        assert!(is_local(remote("2001:db8::abcd"), &interfaces));
        assert!(!is_local(remote("2001:db8:0:1::abcd"), &interfaces));
    }

    #[test]
    fn scope_uses_the_unicast_prefix_when_the_adapter_mask_differs() {
        let interfaces = [
            v4([192, 0, 2, 1], [255, 255, 255, 255], 24),
            v6("2001:db8::1", "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", 64),
        ];

        assert!(is_local(remote("192.0.2.230"), &interfaces));
        assert!(is_local(remote("2001:db8::abcd"), &interfaces));
        assert!(!is_local(remote("192.0.2.255"), &interfaces));
        assert!(!is_local(remote("2001:db8:0:1::abcd"), &interfaces));
    }

    #[test]
    fn zero_or_invalid_prefix_does_not_authorize_unicast() {
        for prefix in [0, 255] {
            let interfaces = [
                v4([192, 0, 2, 1], [255, 255, 255, 0], prefix),
                v6("2001:db8::1", "ffff:ffff:ffff:ffff::", prefix),
            ];
            assert!(!is_local(remote("192.0.2.230"), &interfaces));
            assert!(!is_local(remote("2001:db8::abcd"), &interfaces));
        }
    }

    #[test]
    fn outbound_scope_excludes_own_and_gateway_addresses() {
        let interface = v4([192, 0, 2, 1], [255, 255, 255, 0], 24);
        for name in ["awdl0", "LLW1", "bridge0", "vmnet1", "vmenet0", "feth3"] {
            let mut apple = interface.clone();
            apple.name = name.to_owned();
            assert!(!is_local(remote("192.0.2.230"), &[apple]));
        }
        let snapshot = Snapshot {
            interfaces: vec![interface],
            own: [ip("192.0.2.1")].into(),
            gateways: [ip("192.0.2.2")].into(),
            #[cfg(target_os = "windows")]
            announce: None,
        };
        assert!(!snapshot.allows_probe(remote("192.0.2.1"), is_local));
        assert!(!snapshot.allows_probe(remote("192.0.2.2"), is_local));
        assert!(snapshot.allows_probe(remote("192.0.2.3"), is_local));
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn failed_interface_monitor_refuses_new_sockets_before_tls() {
        use tokio::io::AsyncReadExt;
        use tokio::net::TcpStream;
        use tokio::time::timeout;

        use crate::db::{test_support::memory_pool, DatabaseState};
        use crate::lan::authorization::Authorization;
        use crate::lan::interfaces::Monitor;
        use crate::lan::tls::tests::identity;
        use crate::settings::Clipboard;

        let temporary = tempfile::tempdir().unwrap();
        let endpoint = Arc::new(
            DeliveryEndpoint::new(
                &identity().unwrap(),
                Arc::new(Authorization::open(temporary.path()).unwrap()),
                DatabaseState::new(memory_pool().await),
                Clipboard::default,
                |_| {},
            )
            .unwrap(),
        );
        let monitor = Monitor::start(|| Err(io::Error::other("synthetic read failure")));
        let (socket, port) = Listener::bind(None).unwrap();
        let listener = Listener::start(
            socket,
            port,
            endpoint,
            |_, _| true,
            monitor.subscribe(),
            Pairing::default(),
        );

        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        let mut byte = [0];
        let closed = timeout(Duration::from_secs(1), stream.read(&mut byte))
            .await
            .unwrap();
        assert!(matches!(closed, Ok(0) | Err(_)));
        listener.stop().await;
    }

    #[test]
    fn each_source_holds_a_bounded_number_of_sockets() {
        let sources = SourceSockets::default();
        let first = ip("192.0.2.230");
        let held: Vec<_> = (0..MAX_SOURCE_SOCKETS)
            .map(|_| sources.acquire(first).unwrap())
            .collect();
        assert!(sources.acquire(first).is_none());
        let other = sources.acquire(ip("192.0.2.231")).unwrap();

        drop(held);
        assert!(sources.acquire(first).is_some());
        drop(other);
        assert!(sources.0.lock_or_recover().is_empty());
    }
}
