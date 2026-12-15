//! The ignored tests talk to the real firewall of this PC. Run them by hand, one at a time.

use std::net::{Ipv6Addr, SocketAddr};
use std::time::Duration;

use super::*;

fn total() -> i32 {
    // SAFETY: plain COM calls on live interfaces.
    unsafe { local_policy().unwrap().Rules().unwrap().Count() }.unwrap()
}

#[test]
fn the_moniker_names_the_firewall_policy_class() {
    assert_eq!(
        format!("{NetFwPolicy2:?}"),
        "E2B3C97F-6AE1-41AC-817A-F6F92166D7DD"
    );
}

#[test]
fn a_declined_prompt_is_not_a_system_error() {
    let declined = windows::core::Error::from(HRESULT::from(ERROR_CANCELLED));
    assert!(matches!(
        FirewallError::from(declined),
        FirewallError::Declined
    ));
}

#[test]
fn the_rule_is_worth_what_windows_lets_it_do() {
    use windows::Win32::NetworkManagement::WindowsFirewall::NET_FW_MODIFY_STATE_OK;

    assert_eq!(with_rule(NET_FW_MODIFY_STATE_OK), Access::Open);
    assert_eq!(with_rule(NET_FW_MODIFY_STATE_GP_OVERRIDE), Access::Managed);
    assert_eq!(
        with_rule(NET_FW_MODIFY_STATE_INBOUND_BLOCKED),
        Access::InboundBlocked
    );
}

/// Reads only; needs no elevation and raises no prompt.
#[test]
#[ignore = "reads the real Windows Firewall"]
fn reads_the_real_rules_without_prompting() {
    let _com = ComScope::enter();
    let start = std::time::Instant::now();
    let access = check();
    println!("{} rules, {access:?}, {:?}", total(), start.elapsed());
}

/// The W3a trial: one administrator prompt, then listens on every address while the network is
/// Public. Watch for a second, firewall prompt: there must be none.
#[test]
#[ignore = "raises one administrator prompt and changes the real Windows Firewall"]
fn elevated_rules_open_this_program_without_a_firewall_prompt() {
    let _com = ComScope::enter();
    let before = total();
    let program = current_program().unwrap();
    let absent = |name: &str| format!(r"C:\Plico-trial-absent\{name}.exe");
    let (kept, removed) = (absent("kept"), absent("removed"));

    let elevated = elevated_rules(None).unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for path in [&kept, &removed] {
            let rule = new_rule(path).unwrap();
            // SAFETY: plain COM calls on live interfaces.
            unsafe {
                rule.SetEnabled(windows::Win32::Foundation::VARIANT_FALSE)
                    .unwrap();
                elevated.Add(&rule).unwrap();
            }
        }
        remove_rules(&elevated, &removed).unwrap();
        assert!(!has_rules_to_remove(&removed).unwrap());
        assert!(has_rules_to_remove(&kept).unwrap());

        // SAFETY: as above.
        unsafe { elevated.Add(&new_rule(&program).unwrap()) }.unwrap();
        assert_eq!(check(), Access::Open);
        let with_ours = total();

        let listener =
            std::net::TcpListener::bind(SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0))).unwrap();
        std::thread::sleep(Duration::from_secs(10));
        drop(listener);
        assert_eq!(total(), with_ours, "Windows added rules of its own");
    }));

    for path in [&kept, &removed, &program] {
        remove_rules(&elevated, path).unwrap();
    }
    assert_eq!(total(), before);
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
}
