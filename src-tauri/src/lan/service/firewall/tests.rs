//! Lifecycle with a replaced firewall, on a loopback socket: nothing here prompts or opens a port.

use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::tests::{load, test_service_with};
use super::super::{lan_dir, state, Problem};
use super::*;
use crate::db::test_support::memory_pool;
use crate::db::DatabaseState;
use crate::lan::firewall::{Access, Firewall};
use crate::lan::keystore::memory::MemoryKeyStore;

const ALLOWED: Firewall = Firewall {
    check: || Access::Open,
    allow: |_| Ok(()),
    remove: |_| Ok(()),
};
const MISSING: Firewall = Firewall {
    check: || Access::RuleMissing,
    ..ALLOWED
};

fn bind_loopback(_: Option<u16>) -> std::io::Result<(tokio::net::TcpListener, u16)> {
    let socket = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    socket.set_nonblocking(true)?;
    let port = socket.local_addr()?.port();
    Ok((tokio::net::TcpListener::from_std(socket)?, port))
}

fn never_binds(_: Option<u16>) -> std::io::Result<(tokio::net::TcpListener, u16)> {
    panic!("bound without the firewall rule")
}

async fn started(dir: &tempfile::TempDir, firewall: Firewall) -> LanService {
    let bind = match (firewall.check)() {
        Access::RuleMissing => never_binds,
        Access::Open | Access::Managed | Access::InboundBlocked => bind_loopback,
    };
    let service = test_service_with(firewall, bind);
    let loaded = load(
        dir.path(),
        &service,
        DatabaseState::new(memory_pool().await),
        &MemoryKeyStore::default(),
    );
    service.finish_initialization(loaded, async |_| {}).await;
    service
}

async fn apply(service: &LanService, change: LanChange) -> Result<()> {
    let mut lifecycle = service.0.lifecycle.lock().await;
    lifecycle.apply(&change, &service.0.discovery).await.1
}

fn code(error: &AppError) -> Option<&'static str> {
    match error {
        AppError::Lan { code, .. } => Some(code),
        _ => None,
    }
}

#[tokio::test]
async fn a_missing_rule_refuses_enable_before_binding_or_persisting() {
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, MISSING).await;

    let error = apply(&service, LanChange::Enabled(true)).await.unwrap_err();

    assert_eq!(code(&error), Some("firewallRuleMissing"));
    let status = service.status().await;
    assert!(!status.enabled && !status.listening);
    assert_eq!(status.problem, Some(Problem::FirewallRuleMissing));
    assert!(!lan_dir(dir.path()).join("state.json").exists());
}

#[tokio::test]
async fn a_saved_opt_in_without_its_rule_reports_it_and_does_not_bind() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(lan_dir(dir.path())).unwrap();
    state::write(&lan_dir(dir.path()).join("state.json"), true).unwrap();

    let status = started(&dir, MISSING).await.status().await;

    assert!(status.enabled && !status.listening);
    assert_eq!(status.problem, Some(Problem::FirewallRuleMissing));
}

#[tokio::test]
async fn with_the_rule_lan_listens_stops_and_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, ALLOWED).await;

    for change in [LanChange::Enabled(true), LanChange::Restart] {
        apply(&service, change).await.unwrap();
        let status = service.status().await;
        assert!(status.enabled && status.listening);
        assert_eq!(status.problem, None);
    }

    apply(&service, LanChange::Enabled(false)).await.unwrap();
    assert!(!service.status().await.listening);
}

#[tokio::test]
async fn a_rule_without_effect_is_a_hint_only_while_listening() {
    let cases: [(fn() -> Access, Problem); 2] = [
        (|| Access::Managed, Problem::Managed),
        (|| Access::InboundBlocked, Problem::InboundBlocked),
    ];
    for (check, hint) in cases {
        let dir = tempfile::tempdir().unwrap();
        let service = started(&dir, Firewall { check, ..ALLOWED }).await;

        apply(&service, LanChange::Enabled(true)).await.unwrap();
        let status = service.status().await;
        assert!(status.listening);
        assert_eq!(status.problem, Some(hint));

        apply(&service, LanChange::Enabled(false)).await.unwrap();
        assert_eq!(service.status().await.problem, None);
    }
}

#[tokio::test]
async fn a_declined_prompt_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, ALLOWED).await;
    apply(&service, LanChange::Enabled(true)).await.unwrap();

    let error = service
        .change_rule(|_| Err(FirewallError::Declined), None, |_| Ok(()))
        .await
        .unwrap_err();

    assert_eq!(code(&error), Some("firewallDeclined"));
    let status = service.status().await;
    assert!(status.enabled && status.listening);
}

#[tokio::test]
async fn the_prompt_is_not_raised_when_lan_could_not_start_anyway() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, MISSING).await;
    let prompt = |_: Owner| {
        CALLS.fetch_add(1, Ordering::Relaxed);
        Ok(())
    };

    let refused = service
        .change_rule(prompt, None, |_| Err(Problem::ElevatedUnsupported.into()))
        .await;
    assert_eq!(code(&refused.unwrap_err()), Some("elevatedUnsupported"));

    service.shutdown().await;
    assert!(service.change_rule(prompt, None, |_| Ok(())).await.is_err());
    assert_eq!(CALLS.load(Ordering::Relaxed), 0);
}

#[tokio::test]
async fn the_prompt_leaves_status_readable() {
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, ALLOWED).await;
    let waiting = service.clone();
    let prompt = tokio::spawn(async move {
        let slow = |_: Owner| {
            std::thread::sleep(std::time::Duration::from_millis(300));
            Ok(())
        };
        waiting.change_rule(slow, None, |_| Ok(())).await
    });
    while service.0.firewall_change.try_lock().is_ok() {
        tokio::task::yield_now().await;
    }

    service.status().await;
    assert!(!prompt.is_finished());
    prompt.await.unwrap().unwrap();
}

#[tokio::test]
async fn reset_with_the_rule_turns_lan_off_and_a_plain_reset_keeps_it_on() {
    let dir = tempfile::tempdir().unwrap();
    let service = started(&dir, ALLOWED).await;
    apply(&service, LanChange::Enabled(true)).await.unwrap();

    apply(&service, LanChange::Reset { turn_off: false })
        .await
        .unwrap();
    assert!(service.status().await.listening);

    apply(&service, LanChange::Reset { turn_off: true })
        .await
        .unwrap();
    let status = service.status().await;
    assert!(!status.enabled && !status.listening);
    assert!(!state::read(&lan_dir(dir.path()).join("state.json")).unwrap());
}
