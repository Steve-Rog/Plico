//! Stable results consumed by manual-send notifications.
use super::delivery::client::SendOutcome;
use super::receive::RefusalReason;

/// Result codes shared with the manual send command and its frontend wrapper.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SendResult {
    Delivered,
    Offline,
    ReceiveOff,
    Refused,
    Busy,
    Sensitive,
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
                reason: RefusalReason::Secret | RefusalReason::Empty | RefusalReason::TooLarge,
            } => Self::Refused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn send_codes() {
        use SendOutcome::*;
        for (outcome, code) in [
            (Delivered, "delivered"),
            (Offline, "offline"),
            (Busy, "busy"),
            (Sensitive, "sensitive"),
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
                "refused",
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
