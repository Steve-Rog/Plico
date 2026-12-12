//! One dual-stack listener with a local-interface check ahead of delivery TLS.

use std::io;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use getifaddrs::{Interface, InterfaceFlags};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

use super::delivery::{DeliveryEndpoint, MAX_SOCKET_TASKS};

const INTERFACE_TTL: Duration = Duration::from_secs(1);
const ACCEPT_RETRY: Duration = Duration::from_millis(100);
const BACKLOG: i32 = 32;

pub(super) type LocalPeer = fn(IpAddr, &[Interface]) -> bool;

pub(super) struct Listener {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
    #[cfg(all(test, target_os = "macos"))]
    pub(super) port: u16,
}

impl Listener {
    /// Binds one ephemeral TCP port on IPv4 and IPv6 with the same socket.
    pub(super) fn bind() -> io::Result<TcpListener> {
        let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
        socket.set_only_v6(false)?;
        socket.set_nonblocking(true)?;
        socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)).into())?;
        socket.listen(BACKLOG)?;
        TcpListener::from_std(socket.into())
    }

    /// Takes ownership of the listener and every accepted socket until cancellation.
    pub(super) fn start(
        socket: TcpListener,
        endpoint: Arc<DeliveryEndpoint>,
        local: LocalPeer,
    ) -> Self {
        #[cfg(all(test, target_os = "macos"))]
        let port = socket.local_addr().expect("bound test socket").port();
        let (stop, signal) = watch::channel(false);
        let task = tokio::spawn(serve(socket, endpoint, local, signal));
        Self {
            stop,
            task,
            #[cfg(all(test, target_os = "macos"))]
            port,
        }
    }

    /// Closes the socket and joins every in-flight transport task.
    pub(super) async fn stop(mut self) {
        self.stop.send_replace(true);
        let _ = (&mut self.task).await;
    }

    pub(super) fn is_running(&self) -> bool {
        !self.task.is_finished()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(
    socket: TcpListener,
    endpoint: Arc<DeliveryEndpoint>,
    local: LocalPeer,
    mut stop: watch::Receiver<bool>,
) {
    let mut sockets = JoinSet::new();
    tokio::select! {
        biased;
        _ = stop.changed() => {}
        () = accept(&socket, endpoint, local, &mut sockets) => {}
    }
    drop(socket);
    sockets.shutdown().await;
}

/// Refreshes live interface data at most once per second, even under a connection flood.
async fn accept(
    socket: &TcpListener,
    endpoint: Arc<DeliveryEndpoint>,
    local: LocalPeer,
    sockets: &mut JoinSet<()>,
) {
    let mut interfaces = Vec::new();
    let mut expires = Instant::now();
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
        if Instant::now() >= expires {
            interfaces = tokio::task::spawn_blocking(|| {
                getifaddrs::getifaddrs().map(|interfaces| interfaces.collect())
            })
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
            expires = Instant::now() + INTERFACE_TTL;
        }
        if !local(remote.ip().to_canonical(), &interfaces) {
            log::debug!("LAN dropped a connection outside eligible local subnets");
            continue;
        }

        let endpoint = endpoint.clone();
        sockets.spawn(async move {
            if let Err(error) = endpoint.dispatch(stream).await {
                log::debug!("LAN inbound connection ended: {error}");
            }
        });
    }
}

/// Permits only link-local and unicast addresses on an operational non-loopback subnet.
/// A zero netmask is treated as unknown, never as a route to the whole Internet.
pub(super) fn is_local(ip: IpAddr, interfaces: &[Interface]) -> bool {
    if ip.is_loopback() || ip.is_multicast() || ip.is_unspecified() {
        return false;
    }
    match ip {
        IpAddr::V4(ip) if ip.is_link_local() => return true,
        IpAddr::V6(ip) if ip.is_unicast_link_local() => return true,
        _ => {}
    }

    interfaces.iter().any(|interface| {
        let eligible = interface
            .flags
            .contains(InterfaceFlags::UP | InterfaceFlags::RUNNING)
            && !interface.flags.contains(InterfaceFlags::LOOPBACK);
        let Some(address) = interface.address.ip_addr() else {
            return false;
        };
        if !eligible || address.is_loopback() || address.is_unspecified() {
            return false;
        }
        match (ip, address, interface.address.netmask()) {
            (IpAddr::V4(ip), IpAddr::V4(address), Some(IpAddr::V4(mask)))
                if !mask.is_unspecified() =>
            {
                let mask = u32::from(mask);
                u32::from(ip) & mask == u32::from(address) & mask
            }
            (IpAddr::V6(ip), IpAddr::V6(address), Some(IpAddr::V6(mask)))
                if !mask.is_unspecified() =>
            {
                let mask = u128::from(mask);
                u128::from(ip) & mask == u128::from(address) & mask
            }
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use getifaddrs::{Address, NetworkAddress};

    use super::*;

    #[test]
    fn only_link_local_or_operational_non_loopback_subnets_pass() {
        let mut interface = Interface {
            name: "test".into(),
            #[cfg(target_os = "windows")]
            description: "Synthetic interface".into(),
            index: Some(1),
            flags: InterfaceFlags::UP | InterfaceFlags::RUNNING,
            address: Address::V4(NetworkAddress {
                address: Ipv4Addr::new(192, 0, 2, 1),
                netmask: Some(Ipv4Addr::new(255, 255, 255, 0)),
                associated_address: None,
            }),
        };
        let local = "192.0.2.230".parse().unwrap();
        let outside = "198.51.100.1".parse().unwrap();
        assert!(is_local(local, std::slice::from_ref(&interface)));
        assert!(!is_local(outside, std::slice::from_ref(&interface)));

        interface.flags = InterfaceFlags::RUNNING;
        assert!(!is_local(local, std::slice::from_ref(&interface)));
        interface.flags = InterfaceFlags::UP | InterfaceFlags::RUNNING | InterfaceFlags::LOOPBACK;
        assert!(!is_local(local, &[interface]));
        assert!(!is_local("127.0.0.1".parse().unwrap(), &[]));
        assert!(is_local("169.254.1.2".parse().unwrap(), &[]));
        assert!(is_local("fe80::123".parse().unwrap(), &[]));
    }
}
