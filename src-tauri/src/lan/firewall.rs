//! The Windows Firewall rule that lets other devices reach the LAN listener.
//!
//! `rules` decides, `windows` reads and writes through COM. Elevation happens only in `allow` and
//! `remove`, called from an explicit user action. macOS has no such rule, so there the check is
//! always open and the two actions do nothing.

#[cfg(any(target_os = "windows", test))]
mod rules;
#[cfg(target_os = "windows")]
mod windows;

/// Whether the system lets other devices reach a listener of this program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "only Windows needs a firewall rule")
)]
pub(super) enum Access {
    Open,
    /// The rule is there, but a company policy decides whether it counts.
    Managed,
    /// The rule is there, but Windows is set to refuse every incoming connection.
    InboundBlocked,
    /// Listening now would raise the Windows Firewall prompt, so nothing may bind.
    RuleMissing,
}

#[derive(Debug, thiserror::Error)]
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "only Windows changes firewall rules")
)]
pub(super) enum FirewallError {
    #[error("the administrator prompt was declined")]
    Declined,
    #[error("the firewall rules did not change as requested")]
    NotEffective,
    /// Carries only a system code: rule names and program paths stay out of the logs.
    #[error("firewall call failed ({0})")]
    System(String),
}

/// The raw `HWND` that owns the administrator prompt.
pub(super) type Owner = Option<isize>;

/// The blocking firewall calls the service uses, replaceable in tests.
#[derive(Clone, Copy)]
pub(super) struct Firewall {
    pub(super) check: fn() -> Access,
    pub(super) allow: fn(Owner) -> Result<(), FirewallError>,
    pub(super) remove: fn(Owner) -> Result<(), FirewallError>,
}

impl Firewall {
    #[cfg(target_os = "windows")]
    pub(super) const SYSTEM: Self = Self {
        check: windows::check,
        allow: windows::allow,
        remove: windows::remove,
    };

    #[cfg(not(target_os = "windows"))]
    pub(super) const SYSTEM: Self = Self {
        check: || Access::Open,
        allow: |_| Ok(()),
        remove: |_| Ok(()),
    };
}
