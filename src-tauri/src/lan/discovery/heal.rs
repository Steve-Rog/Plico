//! macOS self-heal for a discovery backend that started while Local Network traffic was blocked.
//!
//! macOS blocks Local Network traffic for a few seconds after a new build launches, and until the
//! user allows the privacy prompt. A backend started in that window can stay deaf to other
//! devices until it is recreated, so while no device is listed the driver recreates it on a
//! bounded schedule. A send that finds no address asks for an early recreate.

#[cfg(target_os = "macos")]
pub(super) use self::macos::Heal;

#[cfg(not(target_os = "macos"))]
pub(super) use self::other::Heal;

#[cfg(target_os = "macos")]
mod macos {
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::sync::{watch, Notify};
    use tokio::time::{sleep, sleep_until, Instant};

    use crate::lan::identity::DeviceId;

    /// Waits before each recreate while nothing is listed; the last delay repeats.
    const DELAYS: [Duration; 4] = [
        Duration::from_secs(10),
        Duration::from_secs(30),
        Duration::from_secs(120),
        Duration::from_secs(600),
    ];

    /// Shared between the discovery driver and the send routes of one run.
    #[derive(Clone)]
    pub(in crate::lan) struct Heal {
        listed: watch::Receiver<Vec<(SocketAddr, Option<DeviceId>)>>,
        poke: Arc<Notify>,
        attempt: Arc<AtomicUsize>,
    }

    impl Heal {
        pub(in crate::lan::discovery) fn new(
            listed: watch::Receiver<Vec<(SocketAddr, Option<DeviceId>)>>,
        ) -> Self {
            Self {
                listed,
                poke: Arc::default(),
                attempt: Arc::default(),
            }
        }

        /// Asks for an early recreate, never sooner than the first delay of a backend session.
        pub(in crate::lan) fn poke(&self) {
            self.poke.notify_one();
        }

        /// Resolves when the current backend should be recreated. Never resolves while a device
        /// is listed; the schedule starts again once the list empties.
        pub(in crate::lan::discovery) async fn wait(self) {
            let started = Instant::now();
            loop {
                let attempt = self.attempt.load(Ordering::Relaxed);
                let delay = DELAYS[attempt.min(DELAYS.len() - 1)];
                tokio::select! {
                    () = sleep(delay) => {}
                    () = self.poke.notified() => sleep_until(started + DELAYS[0]).await,
                }
                if self.listed.borrow().is_empty() {
                    self.attempt
                        .store(attempt.saturating_add(1), Ordering::Relaxed);
                    // The repeating tail would log every 10 minutes on a network with no peer.
                    let level = if attempt < DELAYS.len() - 1 {
                        log::Level::Info
                    } else {
                        log::Level::Debug
                    };
                    log::log!(
                        level,
                        "LAN discovery lists no device; recreating mDNS (attempt {})",
                        attempt + 1
                    );
                    return;
                }

                self.attempt.store(0, Ordering::Relaxed);
                let mut listed = self.listed.clone();
                if listed.wait_for(Vec::is_empty).await.is_err() {
                    return std::future::pending().await;
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn address() -> SocketAddr {
            "192.0.2.10:4000".parse().unwrap()
        }

        #[tokio::test(start_paused = true)]
        async fn recreates_on_a_growing_schedule_while_nothing_is_listed() {
            let (_tx, rx) = watch::channel(Vec::new());
            let heal = Heal::new(rx);

            let start = Instant::now();
            heal.clone().wait().await;
            assert_eq!(start.elapsed(), DELAYS[0]);
            let start = Instant::now();
            heal.clone().wait().await;
            assert_eq!(start.elapsed(), DELAYS[1]);
        }

        #[tokio::test(start_paused = true)]
        async fn a_poke_shortens_the_wait_but_not_below_the_first_delay() {
            let (_tx, rx) = watch::channel(Vec::new());
            let heal = Heal::new(rx);
            heal.attempt.store(3, Ordering::Relaxed);
            heal.poke();

            let start = Instant::now();
            heal.clone().wait().await;
            assert_eq!(start.elapsed(), DELAYS[0]);
        }

        #[tokio::test(start_paused = true)]
        async fn a_listed_device_resets_the_schedule_and_holds_the_backend() {
            let (tx, rx) = watch::channel(vec![(address(), None)]);
            let heal = Heal::new(rx);
            heal.attempt.store(2, Ordering::Relaxed);

            let wait = tokio::spawn(heal.clone().wait());
            sleep(DELAYS[3] * 3).await;
            assert!(!wait.is_finished());
            assert_eq!(heal.attempt.load(Ordering::Relaxed), 0);

            let emptied = Instant::now();
            tx.send_replace(Vec::new());
            wait.await.unwrap();
            assert_eq!(emptied.elapsed(), DELAYS[0]);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod other {
    use std::net::SocketAddr;

    use tokio::sync::watch;

    use crate::lan::identity::DeviceId;

    /// The Windows backend is the system DNS-SD service, which recovers on its own.
    #[derive(Clone)]
    pub(in crate::lan) struct Heal;

    impl Heal {
        pub(in crate::lan::discovery) fn new(
            _listed: watch::Receiver<Vec<(SocketAddr, Option<DeviceId>)>>,
        ) -> Self {
            Self
        }

        pub(in crate::lan) fn poke(&self) {}

        pub(in crate::lan::discovery) async fn wait(self) {
            std::future::pending().await
        }
    }
}
