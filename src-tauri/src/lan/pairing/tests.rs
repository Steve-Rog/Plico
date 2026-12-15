use std::future::{pending, poll_fn, ready, Future};
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use anyhow::{bail, Result};
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::{self, timeout, Instant};

use super::session::{Comparison, Outcome, UserDecision};
use super::tls::PairingTls;
use super::transcript;
use super::window::{PairingSocket, PairingWindow};
use crate::lan::authorization::Authorization;
use crate::lan::hex_bytes::HexBytes;
use crate::lan::identity::DeviceIdentity;
use crate::lan::tls::tests::{identity, loopback};
use crate::lan::tls::DeliveryTls;
use crate::lan::wire::{self, DeviceName, Message};

const TEST_TIMEOUT: Duration = Duration::from_secs(5);

struct Device {
    key: DeviceIdentity,
    peers: Arc<Authorization>,
    dir: TempDir,
    name: DeviceName,
}

impl Device {
    fn new(name: &str) -> Result<Self> {
        let dir = tempfile::tempdir()?;
        Ok(Self {
            key: identity()?,
            peers: Arc::new(Authorization::open(dir.path())?),
            dir,
            name: device_name(name),
        })
    }

    fn window(&self) -> Result<PairingWindow> {
        PairingWindow::open(&self.key, self.name.clone(), Arc::clone(&self.peers))
    }

    fn delivery(&self) -> Result<DeliveryTls> {
        Ok(DeliveryTls::new(&self.key, self.peers.trusted_spkis())?)
    }

    fn assert_empty(&self) {
        assert!(self.peers.trusted_spkis().read().unwrap().is_empty());
        assert!(!self.dir.path().join("lan").join("peers.json").exists());
    }
}

fn device_name(value: &str) -> DeviceName {
    DeviceName::try_from(value.to_owned()).unwrap()
}

async fn tcp_pair() -> Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let (client, (server, _)) = tokio::try_join!(
        TcpStream::connect(listener.local_addr()?),
        listener.accept(),
    )?;
    Ok((client, server))
}

fn unexpected_prompt(_: Comparison) -> std::future::Ready<Option<UserDecision>> {
    panic!("pairing unexpectedly reached comparison");
}

#[tokio::test]
async fn pairing_refuses_this_installations_key_before_comparison() -> Result<()> {
    let device = Device::new("Synthetic device")?;
    let mut initiator = device.window()?;
    let mut responder = device.window()?;
    let (client, server) = tcp_pair().await?;

    let (sent, received) = timeout(TEST_TIMEOUT, async {
        tokio::try_join!(
            initiator.attempt(PairingSocket::Connect(client), unexpected_prompt, pending()),
            responder.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
        )
    })
    .await??;

    // The initiator sees its own key and leaves before it sends a request.
    assert!(matches!(sent, Outcome::ProtocolError));
    assert!(matches!(received, Outcome::Interrupted));
    assert_eq!((initiator.spent(), responder.spent()), (0, 0));
    device.assert_empty();
    Ok(())
}

#[tokio::test]
async fn successful_pairing_persists_both_keys_and_enables_bidirectional_delivery() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let mut a_window = a.window()?;
    let mut b_window = b.window()?;
    // Delivery configs created before pairing must observe subsequent trust changes.
    let a_delivery = a.delivery()?;
    let b_delivery = b.delivery()?;

    let (client, server) = tcp_pair().await?;
    let (a_code, read_a) = oneshot::channel();
    let (b_code, read_b) = oneshot::channel();
    let (a_decide, a_decision) = oneshot::channel();
    let (b_decide, b_decision) = oneshot::channel();

    let user = async {
        let (a_code, b_code): (Comparison, Comparison) = tokio::try_join!(read_a, read_b)?;
        assert_eq!(a_code.code, b_code.code);
        assert!(a_code.code.len() == 6 && a_code.code.bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(a_code.peer_name.as_str(), "Beta");
        assert_eq!(b_code.peer_name.as_str(), "Alpha");
        a.assert_empty();
        b.assert_empty();
        assert!(a_decide.send(UserDecision::Confirmed).is_ok());
        assert!(b_decide.send(UserDecision::Confirmed).is_ok());
        Ok::<_, anyhow::Error>(())
    };
    let (a_result, b_result, ()) = timeout(TEST_TIMEOUT, async {
        tokio::try_join!(
            a_window.attempt(
                PairingSocket::Connect(client),
                |prompt| {
                    assert!(a_code.send(prompt).is_ok());
                    async { a_decision.await.ok() }
                },
                pending()
            ),
            b_window.attempt(
                PairingSocket::Accept(server),
                |prompt| {
                    assert!(b_code.send(prompt).is_ok());
                    async { b_decision.await.ok() }
                },
                pending()
            ),
            user,
        )
    })
    .await??;

    for (outcome, local, peer) in [(a_result, &a, &b), (b_result, &b, &a)] {
        let Outcome::Paired(record) = outcome else {
            bail!("expected a paired outcome, got {outcome}");
        };
        assert_eq!(&record.device_id, peer.key.device_id());
        assert_eq!(&record.spki, peer.key.spki());
        assert!(record.name == peer.name);
        assert!(record.receive_enabled);
        let reopened = Authorization::open(local.dir.path())?;
        assert!(reopened
            .trusted_spkis()
            .read()
            .unwrap()
            .contains(peer.key.spki()));
    }
    assert_eq!(a_window.spent(), 1);
    assert_eq!(b_window.spent(), 1);

    for (sender, receiver, recipient) in [
        (&a_delivery, &b_delivery, &b.key),
        (&b_delivery, &a_delivery, &a.key),
    ] {
        let (client, server) = loopback(
            |io| sender.connect(io, recipient.spki()),
            |io| receiver.accept(io),
        )
        .await?;
        client?;
        server?;
    }

    assert!(a.peers.remove_peer(b.key.device_id().to_owned()).await?);
    let (client, _) = loopback(
        |io| a_delivery.connect(io, b.key.spki()),
        |io| b_delivery.accept(io),
    )
    .await?;
    assert!(client.is_err());
    let (_, server) = loopback(
        |io| b_delivery.connect(io, a.key.spki()),
        |io| a_delivery.accept(io),
    )
    .await?;
    assert!(server.is_err());
    assert_window_refuses(&mut b_window, &a.key).await?;
    Ok(())
}

#[tokio::test]
async fn both_peers_pair_when_confirmations_are_thirty_seconds_apart() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let mut a_window = a.window()?;
    let mut b_window = b.window()?;
    let (client, server) = tcp_pair().await?;
    let (a_prompt, read_a) = oneshot::channel();
    let (b_prompt, read_b) = oneshot::channel();
    let (a_decide, a_decision) = oneshot::channel();
    let (b_decide, b_decision) = oneshot::channel();

    let mut a_pairing = std::pin::pin!(a_window.attempt(
        PairingSocket::Connect(client),
        |comparison| {
            assert!(a_prompt.send(comparison).is_ok());
            async { a_decision.await.ok() }
        },
        pending(),
    ));
    let mut b_pairing = std::pin::pin!(b_window.attempt(
        PairingSocket::Accept(server),
        |comparison| {
            assert!(b_prompt.send(comparison).is_ok());
            async { b_decision.await.ok() }
        },
        pending(),
    ));
    timeout(TEST_TIMEOUT, async {
        tokio::select! {
            prompts = async { tokio::try_join!(read_a, read_b) } => {
                let (a, b) = prompts?;
                assert_eq!(a.code, b.code);
            }
            _ = &mut a_pairing => bail!("initiator finished before comparison"),
            _ = &mut b_pairing => bail!("responder finished before comparison"),
        }
        Ok::<_, anyhow::Error>(())
    })
    .await??;

    time::pause();
    assert!(a_decide.send(UserDecision::Confirmed).is_ok());
    // Poll A after its decision so the test advances time from an active confirmation wait.
    assert!(poll_fn(|cx| Poll::Ready(a_pairing.as_mut().poll(cx).is_pending())).await);
    time::advance(Duration::from_secs(30)).await;
    assert!(
        poll_fn(|cx| Poll::Ready(a_pairing.as_mut().poll(cx).is_pending())).await,
        "the first device must still be waiting for confirmation"
    );
    a.assert_empty();
    b.assert_empty();
    time::resume();

    assert!(b_decide.send(UserDecision::Confirmed).is_ok());
    let (a, b) = timeout(TEST_TIMEOUT, async {
        tokio::try_join!(a_pairing, b_pairing)
    })
    .await??;
    assert!(matches!(a, Outcome::Paired(_)));
    assert!(matches!(b, Outcome::Paired(_)));
    Ok(())
}

#[tokio::test]
async fn local_mismatch_leaves_both_windows_retryable_without_trust() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let mut a_window = a.window()?;
    let mut b_window = b.window()?;
    let (client, server) = tcp_pair().await?;
    let (initiator, responder) = timeout(TEST_TIMEOUT, async {
        tokio::join!(
            a_window.attempt(
                PairingSocket::Connect(client),
                |_| ready(Some(UserDecision::Rejected)),
                pending()
            ),
            b_window.attempt(PairingSocket::Accept(server), |_| pending(), pending()),
        )
    })
    .await?;
    assert!(matches!(initiator?, Outcome::Mismatch));
    assert!(matches!(responder?, Outcome::CancelledRemote));
    a.assert_empty();
    b.assert_empty();
    assert_eq!((a_window.spent(), b_window.spent()), (1, 1));
    Ok(())
}

#[tokio::test]
async fn invalid_reveal_charges_attempt() -> Result<()> {
    for changed_nonce in [true, false] {
        let b = Device::new("Beta")?;
        let a = identity()?;
        let tls = PairingTls::new(&a)?;
        let mut window = b.window()?;
        let (client, server) = tcp_pair().await?;

        let driver = async {
            let mut connection = tls.connect(client).await?;
            let nonce_a = HexBytes([0x42; 32]);
            let committed_to = if changed_nonce {
                "Alpha"
            } else {
                "Changed name"
            };
            let commitment = transcript::commit(a.spki().as_bytes(), committed_to, nonce_a);
            wire::write(
                &mut connection.stream,
                Message::Commit {
                    commitment,
                    name: device_name("Alpha"),
                },
            )
            .await?;
            assert!(matches!(
                wire::read(&mut connection.stream).await?,
                Message::Nonce { .. }
            ));
            let (nonce_a, name) = if changed_nonce {
                (HexBytes([0x43; 32]), device_name("Alpha"))
            } else {
                (nonce_a, device_name("Changed name"))
            };
            wire::write(&mut connection.stream, Message::Reveal { nonce_a, name }).await?;
            assert!(matches!(
                wire::read(&mut connection.stream).await?,
                Message::Reject {}
            ));
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, ()) = timeout(TEST_TIMEOUT, async {
            tokio::try_join!(
                window.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
                driver,
            )
        })
        .await??;
        assert!(matches!(outcome, Outcome::Mismatch));
        assert_eq!(window.spent(), 1);
        b.assert_empty();
    }
    Ok(())
}

#[tokio::test]
async fn responder_spends_only_after_nonce_release_and_refuses_a_fourth_attempt() -> Result<()> {
    let b = Device::new("Beta")?;
    let a = identity()?;
    let tls = PairingTls::new(&a)?;
    let mut window = b.window()?;

    for attempt in 0..=3 {
        let (client, server) = tcp_pair().await?;
        let driver = async {
            let mut connection = tls.connect(client).await?;
            if attempt != 0 {
                let commitment =
                    transcript::commit(a.spki().as_bytes(), "Alpha", HexBytes([0x42; 32]));
                wire::write(
                    &mut connection.stream,
                    Message::Commit {
                        commitment,
                        name: device_name("Alpha"),
                    },
                )
                .await?;
                assert!(matches!(
                    wire::read(&mut connection.stream).await?,
                    Message::Nonce { .. }
                ));
            }
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, ()) = timeout(TEST_TIMEOUT, async {
            tokio::try_join!(
                window.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
                driver,
            )
        })
        .await??;
        assert!(matches!(outcome, Outcome::Interrupted));
        assert_eq!(window.spent(), attempt);
    }
    assert_window_refuses(&mut window, &a).await?;
    b.assert_empty();
    Ok(())
}

#[tokio::test]
async fn incomplete_frame_is_interrupted_and_malformed_frame_is_a_protocol_error() -> Result<()> {
    let a = identity()?;
    let b = Device::new("Beta")?;
    let tls = PairingTls::new(&a)?;
    let mut window = b.window()?;

    for incomplete in [true, false] {
        let (client, server) = tcp_pair().await?;
        let driver = async {
            let mut connection = tls.connect(client).await?;
            let payload = b"{";
            let announced = payload.len() as u32 + u32::from(incomplete);
            connection.stream.write_u32(announced).await?;
            connection.stream.write_all(payload).await?;
            connection.stream.flush().await?;
            if incomplete {
                connection.stream.shutdown().await?;
            }
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, ()) = timeout(TEST_TIMEOUT, async {
            tokio::try_join!(
                window.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
                driver,
            )
        })
        .await??;

        assert!(matches!(
            (incomplete, outcome),
            (true, Outcome::Interrupted) | (false, Outcome::ProtocolError)
        ));
        assert_eq!(window.spent(), 0);
    }
    b.assert_empty();
    Ok(())
}

#[tokio::test]
async fn initiator_spends_only_after_reveal_release() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = identity()?;
    let tls = PairingTls::new(&b)?;
    let mut window = a.window()?;

    for expected in 0..=1 {
        let (client, server) = tcp_pair().await?;
        let driver = async {
            let mut connection = tls.accept(server).await?;
            assert!(matches!(
                wire::read(&mut connection.stream).await?,
                Message::Commit { .. }
            ));
            if expected != 0 {
                let nonce_b = HexBytes([0x42; 32]);
                wire::write(
                    &mut connection.stream,
                    Message::Nonce {
                        nonce_b,
                        name: device_name("Beta"),
                    },
                )
                .await?;
                assert!(matches!(
                    wire::read(&mut connection.stream).await?,
                    Message::Reveal { .. }
                ));
            }
            Ok::<_, anyhow::Error>(())
        };
        let (outcome, ()) = timeout(TEST_TIMEOUT, async {
            tokio::try_join!(
                window.attempt(PairingSocket::Connect(client), |_| pending(), pending()),
                driver,
            )
        })
        .await??;
        assert!(matches!(outcome, Outcome::Interrupted));
        assert_eq!(window.spent(), expected);
    }
    a.assert_empty();
    Ok(())
}

#[tokio::test]
async fn one_sided_trust_after_peer_drops_fails_closed_for_delivery() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let tls = PairingTls::new(&b.key)?;
    let mut window = a.window()?;
    let (client, server) = tcp_pair().await?;

    let driver = async {
        let mut connection = tls.accept(server).await?;
        assert!(matches!(
            wire::read(&mut connection.stream).await?,
            Message::Commit { .. }
        ));
        let nonce_b = HexBytes([0x42; 32]);
        wire::write(
            &mut connection.stream,
            Message::Nonce {
                nonce_b,
                name: b.name.clone(),
            },
        )
        .await?;
        assert!(matches!(
            wire::read(&mut connection.stream).await?,
            Message::Reveal { .. }
        ));
        assert!(matches!(
            wire::read(&mut connection.stream).await?,
            Message::Confirm {}
        ));
        a.assert_empty();
        // Simulate the responder crashing after sending Confirm and before saving the peer.
        wire::write(&mut connection.stream, Message::Confirm {}).await?;
        Ok::<_, anyhow::Error>(())
    };
    let (outcome, ()) = timeout(TEST_TIMEOUT, async {
        tokio::try_join!(
            window.attempt(
                PairingSocket::Connect(client),
                |_| ready(Some(UserDecision::Confirmed)),
                pending()
            ),
            driver,
        )
    })
    .await??;
    assert!(matches!(outcome, Outcome::Paired(_)));
    assert!(a
        .peers
        .trusted_spkis()
        .read()
        .unwrap()
        .contains(b.key.spki()));
    b.assert_empty();

    let a_delivery = a.delivery()?;
    let b_delivery = b.delivery()?;
    let (_, server) = loopback(
        |io| a_delivery.connect(io, b.key.spki()),
        |io| b_delivery.accept(io),
    )
    .await?;
    assert!(server.is_err());
    let (client, _) = loopback(
        |io| b_delivery.connect(io, a.key.spki()),
        |io| a_delivery.accept(io),
    )
    .await?;
    assert!(client.is_err());
    Ok(())
}

#[tokio::test]
async fn handshakes_time_out_on_both_roles_and_the_window_expires() -> Result<()> {
    let device = Device::new("Device")?;
    let mut window = device.window()?;

    for initiator in [true, false] {
        let (io, _idle) = tcp_pair().await?;
        time::pause();
        let start = Instant::now();
        let socket = if initiator {
            PairingSocket::Connect(io)
        } else {
            PairingSocket::Accept(io)
        };
        let outcome = window.attempt(socket, unexpected_prompt, pending()).await?;
        assert!(matches!(outcome, Outcome::Interrupted));
        assert!(
            (Duration::from_secs(10)..=Duration::from_millis(10_010)).contains(&start.elapsed())
        );
        assert_eq!(window.spent(), 0);
        time::resume();
    }

    let (io, _idle) = tcp_pair().await?;
    time::pause();
    time::advance(Duration::from_secs(120)).await;
    assert!(matches!(
        window
            .attempt(PairingSocket::Accept(io), unexpected_prompt, pending())
            .await?,
        Outcome::TimedOut
    ));
    time::resume();
    assert_window_refuses(&mut window, &identity()?).await?;
    Ok(())
}

#[tokio::test]
async fn cancellation_closes_window_before_accepting_tls() -> Result<()> {
    let device = Device::new("Device")?;
    let mut window = device.window()?;
    let (io, _idle) = tcp_pair().await?;
    assert!(matches!(
        window
            .attempt(PairingSocket::Accept(io), unexpected_prompt, ready(()))
            .await?,
        Outcome::Rejected
    ));
    assert_window_refuses(&mut window, &identity()?).await?;

    let mut window = device.window()?;
    window.cancel();
    assert_window_refuses(&mut window, &identity()?).await?;
    Ok(())
}

async fn assert_window_refuses(window: &mut PairingWindow, client: &DeviceIdentity) -> Result<()> {
    let tls = PairingTls::new(client)?;
    let (client, server) = tcp_pair().await?;
    let (client, server) = timeout(TEST_TIMEOUT, async {
        tokio::join!(
            tls.connect(client),
            window.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
        )
    })
    .await?;
    assert!(client.is_err());
    assert!(matches!(server?, Outcome::Closed));
    Ok(())
}

#[tokio::test]
async fn separate_tls_legs_at_a_test_relay_produce_different_codes() -> Result<()> {
    // A six-digit code can collide. Allow one independent sample on that rare outcome.
    for _ in 0..2 {
        let (a_code, b_code) = codes_through_loopback_relay().await?;
        if a_code != b_code {
            return Ok(());
        }
    }
    bail!("split TLS sessions unexpectedly produced matching codes twice")
}

async fn codes_through_loopback_relay() -> Result<(String, String)> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let relay = identity()?;
    let relay_tls = PairingTls::new(&relay)?;
    let mut a_window = a.window()?;
    let mut b_window = b.window()?;
    let (a_socket, left) = tcp_pair().await?;
    let (right, b_socket) = tcp_pair().await?;
    let (a_prompt, read_a) = oneshot::channel();
    let (b_prompt, read_b) = oneshot::channel();
    let (a_reject, reject_a) = oneshot::channel();
    let (b_reject, reject_b) = oneshot::channel();

    // Both legs terminate at the fixture key. Its right-hand commitment must bind
    // that leg's TLS client key, so forwarding the left-hand commitment would fail.
    let relay_exchange = async {
        let (mut left, mut right) =
            tokio::try_join!(relay_tls.accept(left), relay_tls.connect(right))?;
        assert!(matches!(
            wire::read(&mut left.stream).await?,
            Message::Commit { .. }
        ));
        let nonce_a = HexBytes([0x42; 32]);
        let commitment = transcript::commit(relay.spki().as_bytes(), a.name.as_str(), nonce_a);
        wire::write(
            &mut right.stream,
            Message::Commit {
                commitment,
                name: a.name.clone(),
            },
        )
        .await?;
        let responder_nonce = wire::read(&mut right.stream).await?;
        assert!(matches!(responder_nonce, Message::Nonce { .. }));
        wire::write(&mut left.stream, responder_nonce).await?;
        let Message::Reveal { name, .. } = wire::read(&mut left.stream).await? else {
            bail!("expected a reveal from the initiator");
        };
        wire::write(&mut right.stream, Message::Reveal { nonce_a, name }).await?;
        let (left, right) =
            tokio::try_join!(wire::read(&mut left.stream), wire::read(&mut right.stream))?;
        assert!(matches!(
            (left, right),
            (Message::Reject {}, Message::Reject {})
        ));
        Ok::<_, anyhow::Error>(())
    };

    let comparison = async {
        let (a, b): (Comparison, Comparison) = tokio::try_join!(read_a, read_b)?;
        assert_eq!(a.peer_name.as_str(), "Beta");
        assert_eq!(b.peer_name.as_str(), "Alpha");
        assert!(a_reject.send(UserDecision::Rejected).is_ok());
        assert!(b_reject.send(UserDecision::Rejected).is_ok());
        Ok::<_, anyhow::Error>((a.code, b.code))
    };

    let (a_outcome, b_outcome, (), codes) = timeout(TEST_TIMEOUT, async {
        tokio::try_join!(
            a_window.attempt(
                PairingSocket::Connect(a_socket),
                |prompt| {
                    assert!(a_prompt.send(prompt).is_ok());
                    async { reject_a.await.ok() }
                },
                pending()
            ),
            b_window.attempt(
                PairingSocket::Accept(b_socket),
                |prompt| {
                    assert!(b_prompt.send(prompt).is_ok());
                    async { reject_b.await.ok() }
                },
                pending()
            ),
            relay_exchange,
            comparison,
        )
    })
    .await??;

    assert!(matches!(a_outcome, Outcome::Mismatch));
    assert!(matches!(b_outcome, Outcome::Mismatch));
    a.assert_empty();
    b.assert_empty();
    Ok(codes)
}

#[tokio::test]
async fn window_expiry_interrupts_comparison_even_after_peer_confirmed() -> Result<()> {
    let a = Device::new("Alpha")?;
    let b = Device::new("Beta")?;
    let tls = PairingTls::new(&b.key)?;
    let mut window = a.window()?;
    let (client, server) = tcp_pair().await?;
    let (a_prompt, read_a) = oneshot::channel();

    let driver = async {
        let mut connection = tls.accept(server).await?;
        assert!(matches!(
            wire::read(&mut connection.stream).await?,
            Message::Commit { .. }
        ));
        let nonce_b = HexBytes([0x42; 32]);
        wire::write(
            &mut connection.stream,
            Message::Nonce {
                nonce_b,
                name: b.name.clone(),
            },
        )
        .await?;
        assert!(matches!(
            wire::read(&mut connection.stream).await?,
            Message::Reveal { .. }
        ));
        wire::write(&mut connection.stream, Message::Confirm {}).await?;

        let _: Comparison = read_a.await?;
        time::pause();
        time::advance(Duration::from_secs(8)).await;
        a.assert_empty();
        time::advance(Duration::from_secs(120)).await;
        Ok::<_, anyhow::Error>(connection)
    };

    let (outcome, _connection) = tokio::try_join!(
        window.attempt(
            PairingSocket::Connect(client),
            |prompt| {
                assert!(a_prompt.send(prompt).is_ok());
                pending()
            },
            pending()
        ),
        driver,
    )?;
    time::resume();
    assert!(matches!(outcome, Outcome::TimedOut));
    assert_eq!(window.spent(), 1);
    a.assert_empty();
    assert_window_refuses(&mut window, &b.key).await?;
    Ok(())
}

#[tokio::test]
async fn idle_tls_client_releases_the_responder_lane_before_the_frame_deadline() -> Result<()> {
    let a = Device::new("Synthetic Alpha")?;
    let b = Device::new("Synthetic Beta")?;
    let tls = PairingTls::new(&a.key)?;
    let mut window = b.window()?;
    let (client, server) = tcp_pair().await?;
    let driver = async {
        let connection = tls.connect(client).await?;
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
        time::pause();
        let start = Instant::now();
        time::advance(Duration::from_secs(4)).await;
        Ok::<_, anyhow::Error>((connection, start))
    };
    let (outcome, (_connection, start)) = tokio::try_join!(
        window.attempt(PairingSocket::Accept(server), unexpected_prompt, pending()),
        driver
    )?;
    assert!(Instant::now() - start < Duration::from_secs(10));
    time::resume();
    assert!(matches!(outcome, Outcome::Interrupted));
    assert_eq!(window.spent(), 0);
    Ok(())
}
