//! Injected discovery backend with synthetic DNS events and lifecycle faults.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use super::{DeviceName, Discovery, Event, Factory};
use crate::core::sync::LockExt;
use crate::lan::interfaces::Snapshot;

const CAPACITY: usize = 64;

#[derive(Clone, Default)]
pub(in crate::lan) struct Memory(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    events: Option<mpsc::Sender<Event>>,
    announcement: Option<(String, u16)>,
    pairing: Option<DeviceName>,
    fail_announce: bool,
    rebind: bool,
    starts: usize,
}

impl Memory {
    pub(in crate::lan) fn factory(&self) -> Factory {
        let memory = self.clone();
        Arc::new(move |_| Ok(Box::new(memory.backend())))
    }

    pub(super) fn backend(&self) -> impl Discovery {
        let (send, receive) = mpsc::channel(CAPACITY);
        self.0.lock_or_recover().events = Some(send);
        Backend {
            memory: self.clone(),
            receive,
        }
    }

    pub(in crate::lan) fn announcement(&self) -> Option<(String, u16)> {
        self.0.lock_or_recover().announcement.clone()
    }

    pub(in crate::lan) fn fail_next_announce(&self) {
        self.0.lock_or_recover().fail_announce = true;
    }

    pub(in crate::lan) fn starts(&self) -> usize {
        self.0.lock_or_recover().starts
    }

    pub(in crate::lan) fn overflow(&self) {
        for _ in 0..=CAPACITY {
            self.goodbye("overflow");
        }
    }

    pub(super) fn rebind_on_change(&self) {
        self.0.lock_or_recover().rebind = true;
    }

    #[cfg_attr(
        not(target_os = "macos"),
        allow(dead_code, reason = "used only by the macOS listener tests")
    )]
    pub(in crate::lan) fn pairing(&self) -> Option<DeviceName> {
        self.0.lock_or_recover().pairing.clone()
    }

    pub(in crate::lan) fn resolve(&self, instance: &str, address: SocketAddr) {
        self.resolve_pairing(instance, address, None);
    }

    pub(in crate::lan) fn resolve_pairing(
        &self,
        instance: &str,
        address: SocketAddr,
        pairing: Option<DeviceName>,
    ) {
        self.send(Event::Resolved {
            instance: instance.into(),
            version_ok: true,
            pairing,
            addresses: vec![address],
            ttl: None,
        });
    }

    pub(in crate::lan) fn goodbye(&self, instance: &str) {
        self.send(Event::Goodbye(instance.into()));
    }

    fn send(&self, event: Event) {
        let mut state = self.0.lock_or_recover();
        if state
            .events
            .as_ref()
            .is_some_and(|send| send.try_send(event).is_err())
        {
            // Model mdns-sd dropping its overflowing subscription.
            state.events = None;
        }
    }
}

struct Backend {
    memory: Memory,
    receive: mpsc::Receiver<Event>,
}

#[async_trait::async_trait]
impl Discovery for Backend {
    async fn announce(
        &mut self,
        instance: &str,
        port: u16,
        _snapshot: &Snapshot,
        pairing: Option<&DeviceName>,
    ) -> anyhow::Result<()> {
        let mut state = self.memory.0.lock_or_recover();
        state.starts += 1;
        anyhow::ensure!(
            !std::mem::take(&mut state.fail_announce),
            "synthetic announcement failure"
        );
        state.announcement = Some((instance.into(), port));
        state.pairing = pairing.cloned();
        Ok(())
    }

    async fn update_txt(
        &mut self,
        _: &str,
        _: u16,
        _: &Snapshot,
        pairing: Option<&DeviceName>,
    ) -> anyhow::Result<()> {
        self.memory.0.lock_or_recover().pairing = pairing.cloned();
        Ok(())
    }

    async fn browse(&mut self) -> anyhow::Result<Option<Event>> {
        Ok(self.receive.recv().await)
    }

    fn interfaces_changed(&mut self, _: &Snapshot) -> anyhow::Result<bool> {
        Ok(std::mem::take(&mut self.memory.0.lock_or_recover().rebind))
    }

    async fn withdraw(&mut self) {
        let mut state = self.memory.0.lock_or_recover();
        state.announcement = None;
        state.pairing = None;
    }

    fn shutdown(&mut self) {
        self.memory.0.lock_or_recover().events = None;
    }
}
