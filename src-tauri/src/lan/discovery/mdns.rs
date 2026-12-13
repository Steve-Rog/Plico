use std::net::{SocketAddr, SocketAddrV6};
use std::time::Duration;

use mdns_sd::{IfKind, IfPredicate, ScopedIp, ServiceDaemon, ServiceEvent, ServiceInfo};

use super::{instance_key, Discovery, Event, MAX_ENDPOINTS, SERVICE, VERSION};
use crate::lan::listener::eligible;

pub(super) struct Mdns {
    daemon: ServiceDaemon,
    events: Option<mdns_sd::Receiver<ServiceEvent>>,
    registration: Option<String>,
    closed: bool,
}

impl Mdns {
    pub(super) fn new() -> anyhow::Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let backend = Self {
            daemon,
            events: None,
            registration: None,
            closed: false,
        };
        backend
            .daemon
            .disable_interface(IfKind::Predicate(IfPredicate::new(|iface| {
                !eligible(iface)
            })))?;
        Ok(backend)
    }

    fn resolved(service: &mdns_sd::ResolvedService) -> Option<Event> {
        let instance = instance_key(service.get_fullname())?;
        let version_ok = service.get_property_val_str("v") == Some(VERSION);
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
            addresses,
            ttl: None,
        })
    }
}

impl Discovery for Mdns {
    async fn announce(&mut self, instance: &str, port: u16) -> anyhow::Result<()> {
        let info = ServiceInfo::new(
            SERVICE,
            instance,
            &format!("{instance}.local."),
            "",
            port,
            [("v", VERSION)].as_slice(),
        )?
        .enable_addr_auto();
        let fullname = info.get_fullname().to_owned();
        self.daemon.register(info)?;
        self.registration = Some(fullname);
        self.events = Some(self.daemon.browse(SERVICE)?);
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

    async fn withdraw(&mut self) {
        if let Some(fullname) = self.registration.take() {
            match self.daemon.unregister(&fullname) {
                Ok(result) => {
                    if !matches!(
                        tokio::time::timeout(Duration::from_millis(700), result.recv_async()).await,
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
