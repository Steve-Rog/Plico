use crate::i18n::lan_send::{OutcomeText, THIS_KIND};
use crate::lan::SendResult;

/// Why a LAN send did not deliver, in English.
pub fn problem(result: SendResult, device: &str, this_device: &str) -> Option<OutcomeText> {
    let text = match result {
        SendResult::Delivered => return None,
        SendResult::Offline => OutcomeText::new(
            format!("Can't reach {device}"),
            "Check that it's on, with Plico open and on the same network.",
        ),
        SendResult::ReceiveOff => OutcomeText::new(
            format!("{device} doesn't receive from this {THIS_KIND}"),
            format!("On {device}, turn on \"Receive\" for {this_device} in Preferences → Devices."),
        ),
        SendResult::Refused => OutcomeText::new(
            format!("{device} refused the text"),
            "It's empty or too long for that device.",
        ),
        SendResult::RefusedSensitive => OutcomeText::new(
            format!("{device} doesn't accept sensitive content"),
            format!("On {device}, turn on \"Allow sensitive content\" in Preferences → Devices. \"Save Sensitive Content\" must be on too."),
        ),
        SendResult::Busy => OutcomeText::new(format!("{device} is busy"), "Try again in a moment."),
        SendResult::Sensitive => OutcomeText::new(
            "Private card",
            "To send it, turn on \"Allow sensitive content\" in Preferences → Devices.",
        ),
        SendResult::Protected => OutcomeText::new(
            "Protected card",
            "It comes from a password manager or an excluded app: Plico doesn't send it.",
        ),
        SendResult::TooLarge => OutcomeText::new("Text too long to send", "The maximum is 256 KB."),
        SendResult::Incompatible => OutcomeText::new(
            "Incompatible Plico versions",
            format!("Update Plico on this {THIS_KIND} and on {device}."),
        ),
        SendResult::Unconfirmed => OutcomeText::new(
            "Delivery not confirmed",
            format!("{device} may have received it: check its history before sending again."),
        ),
        SendResult::NotPaired => OutcomeText::new(
            format!("{device} doesn't recognize this {THIS_KIND}"),
            "Pair them again.",
        ),
        SendResult::Failed => {
            OutcomeText::new("Couldn't send", format!("The text didn't reach {device}."))
        }
        SendResult::Cancelled => OutcomeText::new(
            "Sending cancelled",
            format!("Sharing was turned off or {device} is no longer paired."),
        ),
    };

    Some(text)
}
