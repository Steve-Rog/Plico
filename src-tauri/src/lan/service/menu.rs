//! What the card menu can offer for "Send to", read without waiting on LAN edits.

use std::time::Duration;

use serde::Serialize;

use super::LanService;
use crate::lan::delivery::client::SendOutcome;
use crate::lan::identity::DeviceId;
use crate::lan::wire::DeviceName;

/// Longest wait for a LAN edit in progress: past it the menu opens without "Send to".
const MENU_WAIT: Duration = Duration::from_millis(100);

/// What the menu says about the card before the devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SendHint {
    /// A recognized secret the user chose to allow: a warning, the card can leave.
    Sensitive,
    /// A recognized secret, and sending those is off.
    SensitiveOff,
    /// A password manager's copy or a card from an excluded app.
    Protected,
    TooLarge,
}

impl SendHint {
    /// Whether the card stays on this device.
    pub(crate) fn blocks(self) -> bool {
        self != Self::Sensitive
    }
}

/// A paired device as the menu and the send command name it.
#[derive(Clone, Serialize)]
pub(crate) struct SendDevice {
    pub(crate) id: DeviceId,
    pub(crate) name: DeviceName,
    /// A discovery hint: an offline device can still be picked.
    #[serde(skip)]
    pub(crate) online: bool,
}

/// The "Send to" entry of one card, as it was when the menu opened.
#[derive(Clone)]
pub(crate) struct SendMenu {
    pub(crate) hint: Option<SendHint>,
    pub(crate) devices: Vec<SendDevice>,
}

impl LanService {
    /// The "Send to" entry for a card; `None` hides it: LAN is not running, or the card has no
    /// text to send. The card goes through the same check as the send itself.
    pub(crate) async fn send_menu(&self, item_id: &str) -> Option<SendMenu> {
        let (endpoint, peers) = {
            let lifecycle = tokio::time::timeout(MENU_WAIT, self.0.lifecycle.lock())
                .await
                .inspect_err(|_| log::debug!("LAN send entry hidden: the service is busy"))
                .ok()?;
            let (endpoint, _) = lifecycle.sender()?;
            (endpoint.clone(), lifecycle.peers())
        };
        let hint = match endpoint.check_item(item_id).await {
            Ok(sensitive) => sensitive.then_some(SendHint::Sensitive),
            Err(SendOutcome::Sensitive) => Some(SendHint::SensitiveOff),
            Err(SendOutcome::Protected) => Some(SendHint::Protected),
            Err(SendOutcome::TooLarge) => Some(SendHint::TooLarge),
            Err(_) => return None,
        };

        let mut devices: Vec<_> = peers
            .into_iter()
            .map(|peer| SendDevice {
                id: peer.device_id,
                name: peer.name,
                online: peer.online,
            })
            .collect();
        devices.sort_by_cached_key(|device| device.name.as_str().to_lowercase());

        Some(SendMenu { hint, devices })
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
impl SendDevice {
    /// A synthetic device whose ID only has to be well formed.
    pub(crate) fn fixture(name: &str, online: bool) -> Self {
        Self {
            id: DeviceId::parse("ab".repeat(32)).unwrap(),
            name: DeviceName::try_from(name.to_owned()).unwrap(),
            online,
        }
    }
}
