use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;

use super::{Discovery, Event};
use crate::core::sync::LockExt;

#[derive(Clone, Default)]
pub(in crate::lan) struct Memory(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    events: Option<mpsc::Sender<Event>>,
    announcement: Option<(String, u16)>,
}

impl Memory {
    pub(super) fn backend(&self) -> impl Discovery {
        let (send, receive) = mpsc::channel(64);
        self.0.lock_or_recover().events = Some(send);
        Backend(self.clone(), receive)
    }

    pub(in crate::lan) fn announcement(&self) -> Option<(String, u16)> {
        self.0.lock_or_recover().announcement.clone()
    }

    pub(in crate::lan) fn resolve(&self, instance: &str, address: std::net::SocketAddr) {
        self.send(Event::Resolved {
            instance: instance.into(),
            version_ok: true,
            addresses: vec![address],
            ttl: None,
        });
    }

    pub(in crate::lan) fn goodbye(&self, instance: &str) {
        self.send(Event::Goodbye(instance.into()));
    }

    fn send(&self, event: Event) {
        self.0
            .lock_or_recover()
            .events
            .as_ref()
            .unwrap()
            .try_send(event)
            .unwrap();
    }
}

struct Backend(Memory, mpsc::Receiver<Event>);

impl Discovery for Backend {
    async fn announce(&mut self, instance: &str, port: u16) -> anyhow::Result<()> {
        self.0 .0.lock_or_recover().announcement = Some((instance.into(), port));
        Ok(())
    }

    async fn browse(&mut self) -> anyhow::Result<Option<Event>> {
        Ok(self.1.recv().await)
    }

    async fn withdraw(&mut self) {
        self.0 .0.lock_or_recover().announcement = None;
    }

    fn shutdown(&mut self) {
        self.0 .0.lock_or_recover().events = None;
    }
}
