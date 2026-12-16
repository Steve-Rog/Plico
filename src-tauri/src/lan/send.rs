//! Stable results of a manual send, and how the user learns about them.

use serde::Serialize;
use tauri::AppHandle;

use super::delivery::client::SendOutcome;
use super::receive::RefusalReason;
use super::{DeviceId, DeviceName, LanService};
use crate::i18n::lan_send::OutcomeText;

/// Result codes shared with the manual send command and its frontend wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SendResult {
    Delivered,
    Offline,
    ReceiveOff,
    Refused,
    /// The other device does not take recognized secrets.
    RefusedSensitive,
    Busy,
    Sensitive,
    Protected,
    TooLarge,
    Incompatible,
    Unconfirmed,
    NotPaired,
    Failed,
    Cancelled,
}

impl From<SendOutcome> for SendResult {
    fn from(outcome: SendOutcome) -> Self {
        use SendOutcome::*;
        match outcome {
            Delivered => Self::Delivered,
            Offline => Self::Offline,
            Busy => Self::Busy,
            Sensitive => Self::Sensitive,
            Protected => Self::Protected,
            TooLarge => Self::TooLarge,
            Incompatible => Self::Incompatible,
            Unconfirmed => Self::Unconfirmed,
            NotPaired => Self::NotPaired,
            Cancelled => Self::Cancelled,
            Failed | LocalError | NotText => Self::Failed,
            Refused {
                reason: RefusalReason::ReceiveOff,
            } => Self::ReceiveOff,
            Refused {
                reason: RefusalReason::Secret,
            } => Self::RefusedSensitive,
            Refused {
                reason: RefusalReason::Empty | RefusalReason::TooLarge,
            } => Self::Refused,
        }
    }
}

/// What the shelf needs to close its "sending" toast.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SendReport {
    result: SendResult,
    /// Localized explanation; absent when the text was delivered.
    problem: Option<OutcomeText>,
    /// Whether the shelf tells the user. False once it closed: a problem went to a system
    /// notification, a delivery needs no word.
    toast: bool,
}

/// Where an outcome is told.
#[derive(Debug, PartialEq, Eq)]
enum Channel {
    Toast,
    Notification,
    Nowhere,
}

fn channel(result: SendResult, shelf_open: bool) -> Channel {
    match (shelf_open, result) {
        (true, _) => Channel::Toast,
        (false, SendResult::Delivered) => Channel::Nowhere,
        (false, _) => Channel::Notification,
    }
}

/// Sends one card and tells the outcome where the user is looking. `menu_name` is the device as
/// the menu showed it, used only when its pairing is gone by now.
pub(crate) async fn send_item(
    app: &AppHandle,
    service: &LanService,
    item_id: &str,
    device_id: &DeviceId,
    menu_name: &DeviceName,
) -> SendReport {
    let (this_device, paired_name) = service.names(device_id).await;
    let name = paired_name.as_ref().unwrap_or(menu_name);
    let result = service.send(item_id, device_id).await;
    let language = crate::i18n::current_language(app);
    let problem = crate::i18n::lan_send::problem(language, result, name.as_str(), &this_device);
    let channel = channel(result, crate::window::is_clipboard_open(app));
    if let (Channel::Notification, Some(text)) = (&channel, &problem) {
        notify(app, text);
    }

    SendReport {
        result,
        problem,
        toast: channel == Channel::Toast,
    }
}

/// The text names the device, never the card, and stays out of the log.
fn notify(app: &AppHandle, text: &OutcomeText) {
    use tauri_plugin_notification::NotificationExt;

    let notification = app.notification().builder();
    if let Err(error) = notification.title(&text.title).body(&text.body).show() {
        log::warn!("LAN send notification failed: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_problems_reach_the_user_once_the_shelf_closed() {
        for result in [SendResult::Delivered, SendResult::Offline] {
            assert_eq!(channel(result, true), Channel::Toast);
        }
        assert_eq!(channel(SendResult::Delivered, false), Channel::Nowhere);
        assert_eq!(channel(SendResult::Offline, false), Channel::Notification);
        assert_eq!(channel(SendResult::Cancelled, false), Channel::Notification);
    }

    #[test]
    fn send_codes() {
        use SendOutcome::*;
        for (outcome, code) in [
            (Delivered, "delivered"),
            (Offline, "offline"),
            (Busy, "busy"),
            (Sensitive, "sensitive"),
            (Protected, "protected"),
            (TooLarge, "tooLarge"),
            (Incompatible, "incompatible"),
            (Unconfirmed, "unconfirmed"),
            (NotPaired, "notPaired"),
            (Cancelled, "cancelled"),
            (Failed, "failed"),
            (LocalError, "failed"),
            (NotText, "failed"),
            (
                Refused {
                    reason: RefusalReason::ReceiveOff,
                },
                "receiveOff",
            ),
            (
                Refused {
                    reason: RefusalReason::Secret,
                },
                "refusedSensitive",
            ),
            (
                Refused {
                    reason: RefusalReason::TooLarge,
                },
                "refused",
            ),
            (
                Refused {
                    reason: RefusalReason::Empty,
                },
                "refused",
            ),
        ] {
            assert_eq!(
                serde_json::to_value(SendResult::from(outcome)).unwrap(),
                code
            );
        }
    }
}
