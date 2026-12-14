//! macOS DNS-SD backed by the mDNS service daemon.

use std::collections::HashSet;
use std::net::{SocketAddr, SocketAddrV6};
use std::time::Duration;

use if_addrs::Interface;
use mdns_sd::{IfKind, IfPredicate, ScopedIp, ServiceDaemon, ServiceEvent, ServiceInfo};

use super::{instance_key, DeviceName, Discovery, Event, MAX_ENDPOINTS, SERVICE, VERSION};
use crate::lan::interfaces::{eligible, Snapshot};

const WITHDRAW_TIMEOUT: Duration = Duration::from_millis(700);

/// Maintains a macOS announcement and replays cached hints after scope changes.
pub(super) struct Mdns {
    daemon: ServiceDaemon,
    events: Option<mdns_sd::Receiver<ServiceEvent>>,
    registration: Option<String>,
    interfaces: HashSet<Interface>,
    closed: bool,
}

impl Mdns {
    pub(super) fn new() -> anyhow::Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let backend = Self {
            daemon,
            events: None,
            registration: None,
            interfaces: HashSet::new(),
            closed: false,
        };
        backend
            .daemon
            .disable_interface(IfKind::Predicate(IfPredicate::new(|iface| {
                !eligible(iface)
            })))?;
        Ok(backend)
    }

    /// Replaces the subscription and replays its cached hints.
    fn rebrowse(&mut self) -> anyhow::Result<()> {
        // mdns-sd replaces the existing listener and clears its retransmissions
        // on Browse. StopBrowse would also purge the cache we need to replay.
        self.events = Some(self.daemon.browse(SERVICE)?);
        Ok(())
    }

    /// Converts the daemon's resolved hint into scoped sockets for TLS identification.
    fn resolved(service: &mdns_sd::ResolvedService) -> Option<Event> {
        let instance = instance_key(service.get_fullname())?;
        // DNS-SD TXT keys are case insensitive (RFC 6763 §6.4). The library's TXT
        // lookup implements this, and the version value itself must match exactly.
        let version_ok = service.get_property_val("v").flatten() == Some(VERSION.as_bytes());
        let pairing = if service.get_property_val("pair").flatten() == Some(b"1") {
            service
                .get_property_val("n")
                .flatten()
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .and_then(|name| DeviceName::try_from(name.to_owned()).ok())
        } else {
            None
        };
        let port = service.get_port();
        let addresses = service
            .get_addresses()
            .iter()
            .filter_map(|address| match address {
                ScopedIp::V4(ip) => Some(SocketAddr::from((*ip.addr(), port))),
                ScopedIp::V6(ip) => Some(SocketAddr::V6(SocketAddrV6::new(
                    *ip.addr(),
                    port,
                    0,
                    if ip.addr().is_unicast_link_local() {
                        ip.scope_id().index
                    } else {
                        0
                    },
                ))),
                _ => None,
            })
            .take(MAX_ENDPOINTS)
            .collect();

        // The daemon emits ServiceRemoved on PTR expiry or goodbye. Its public resolved
        // service carries no TTL, so it remains the source of truth for the cache lifetime.
        Some(Event::Resolved {
            instance,
            version_ok,
            pairing,
            addresses,
            ttl: None,
        })
    }
}

#[async_trait::async_trait]
impl Discovery for Mdns {
    async fn announce(
        &mut self,
        instance: &str,
        port: u16,
        snapshot: &Snapshot,
        pairing: Option<&DeviceName>,
    ) -> anyhow::Result<()> {
        self.update_txt(instance, port, snapshot, pairing).await?;
        self.rebrowse()?;
        self.interfaces = snapshot.interfaces.iter().cloned().collect();
        Ok(())
    }

    async fn update_txt(
        &mut self,
        instance: &str,
        port: u16,
        _snapshot: &Snapshot,
        pairing: Option<&DeviceName>,
    ) -> anyhow::Result<()> {
        let mut txt = vec![("v", VERSION)];
        if let Some(name) = pairing {
            txt.extend([("pair", "1"), ("n", name.as_str())]);
        }
        let info = ServiceInfo::new(
            SERVICE,
            instance,
            &format!("{instance}.local."),
            "",
            port,
            txt.as_slice(),
        )?
        .enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        self.daemon.register(info)?;
        self.registration = Some(fullname);
        Ok(())
    }

    async fn browse(&mut self) -> anyhow::Result<Option<Event>> {
        let Some(events) = self.events.as_ref() else {
            return Ok(None);
        };
        while let Ok(event) = events.recv_async().await {
            let event = match event {
                ServiceEvent::ServiceResolved(service) => Self::resolved(&service),
                ServiceEvent::ServiceRemoved(_, fullname) => {
                    instance_key(&fullname).map(Event::Goodbye)
                }
                _ => None,
            };
            if event.is_some() {
                return Ok(event);
            }
        }
        anyhow::bail!("mDNS browse event stream closed");
    }

    fn interfaces_changed(&mut self, snapshot: &Snapshot) -> anyhow::Result<bool> {
        let interfaces: HashSet<_> = snapshot.interfaces.iter().cloned().collect();
        if self.interfaces != interfaces {
            self.rebrowse()?;
            self.interfaces = interfaces;
        }
        Ok(false)
    }

    async fn withdraw(&mut self) {
        if let Some(fullname) = self.registration.take() {
            match self.daemon.unregister(&fullname) {
                Ok(result) => {
                    if !matches!(
                        tokio::time::timeout(WITHDRAW_TIMEOUT, result.recv_async()).await,
                        Ok(Ok(mdns_sd::UnregisterStatus::OK))
                    ) {
                        log::debug!("LAN mDNS withdrawal was not confirmed");
                    }
                }
                Err(_) => log::debug!("LAN mDNS could not queue a withdrawal"),
            }
        }
    }

    fn shutdown(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        if self.events.take().is_some() {
            let _ = self.daemon.stop_browse(SERVICE);
        }
        let _ = self.daemon.shutdown();
    }
}

impl Drop for Mdns {
    fn drop(&mut self) {
        if let Some(fullname) = self.registration.take() {
            let _ = self.daemon.unregister(&fullname);
        }
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use if_addrs::{IfAddr, IfOperStatus, Ifv6Addr, Interface};
    use std::net::{Ipv6Addr, SocketAddrV6};

    fn scoped(address: &str) -> ScopedIp {
        ScopedIp::from(&Interface {
            name: "test".into(),
            index: Some(7),
            oper_status: IfOperStatus::Up,
            is_p2p: false,
            addr: IfAddr::V6(Ifv6Addr {
                ip: address.parse().unwrap(),
                netmask: Ipv6Addr::UNSPECIFIED,
                prefixlen: 64,
                broadcast: None,
            }),
        })
    }

    #[test]
    fn scope_change_replaces_the_browse_subscription_without_reannouncing() {
        let mut backend = Mdns::new().unwrap();
        backend.daemon.disable_interface(IfKind::All).unwrap();
        backend.rebrowse().unwrap();
        let original = backend.events.as_ref().unwrap().clone();
        let snapshot = Snapshot {
            interfaces: vec![Interface {
                name: "test".into(),
                index: Some(7),
                oper_status: IfOperStatus::Up,
                is_p2p: false,
                addr: IfAddr::V6(Ifv6Addr {
                    ip: "fe80::a".parse().unwrap(),
                    netmask: Ipv6Addr::UNSPECIFIED,
                    prefixlen: 64,
                    broadcast: None,
                }),
            }],
            ..Snapshot::default()
        };
        assert!(!backend.interfaces_changed(&snapshot).unwrap());
        let next = backend.events.as_ref().unwrap().clone();
        assert!(matches!(
            next.recv_timeout(Duration::from_secs(2)),
            Ok(ServiceEvent::SearchStarted(_))
        ));
        assert!(matches!(
            original.recv_timeout(Duration::from_secs(2)),
            Ok(ServiceEvent::SearchStarted(_))
        ));
        while original.recv_timeout(Duration::from_secs(2)).is_ok() {}
        assert!(original.is_disconnected());
        assert!(!backend.interfaces_changed(&snapshot).unwrap());
        assert!(backend.events.as_ref().unwrap().same_channel(&next));
    }

    #[test]
    fn resolves_a_pairing_hint_only_with_the_flag_and_a_valid_name() {
        for (flag, name, expected) in [
            ("1", "Synthetic device", true),
            ("0", "Synthetic device", false),
            ("1", "", false),
            ("1", "Name\nBreak", false),
        ] {
            let info = ServiceInfo::new(
                SERVICE,
                "test",
                "test.local.",
                "",
                4321,
                &[("v", "1"), ("PAIR", flag), ("N", name)][..],
            )
            .unwrap()
            .as_resolved_service();
            let Some(Event::Resolved { pairing, .. }) = Mdns::resolved(&info) else {
                panic!("expected a resolved service");
            };
            assert_eq!(pairing.is_some(), expected);
        }

        let info = ServiceInfo::new(
            SERVICE,
            "test",
            "test.local.",
            "",
            4321,
            &[("v", "1"), ("n", "Synthetic device")][..],
        )
        .unwrap()
        .as_resolved_service();
        assert!(matches!(
            Mdns::resolved(&info),
            Some(Event::Resolved { pairing: None, .. })
        ));
    }

    #[test]
    fn resolution_applies_scope_only_to_link_local_and_checks_txt_version() {
        for (version, valid) in [("1", true), ("2", false)] {
            let mut service = ServiceInfo::new(
                SERVICE,
                "test",
                "test.local.",
                "",
                4321,
                &[("V", version)][..],
            )
            .unwrap()
            .as_resolved_service();
            service.addresses = [scoped("fe80::a"), scoped("2001:db8::a")].into();
            let Some(Event::Resolved {
                version_ok,
                mut addresses,
                ..
            }) = Mdns::resolved(&service)
            else {
                panic!("expected a resolved service");
            };
            assert_eq!(version_ok, valid);
            addresses.sort_unstable();
            let mut expected = [
                SocketAddrV6::new("fe80::a".parse().unwrap(), 4321, 0, 7).into(),
                SocketAddrV6::new("2001:db8::a".parse().unwrap(), 4321, 0, 0).into(),
            ];
            expected.sort_unstable();
            assert_eq!(addresses, expected);
        }
    }
}
