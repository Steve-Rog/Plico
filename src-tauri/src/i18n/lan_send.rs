//! Outcome of a manual LAN send, for the shelf's toast and the system notification.

use serde::Serialize;

use crate::lan::SendResult;
use crate::settings::Language;

/// How these texts call this computer.
#[cfg(target_os = "macos")]
pub(super) const THIS_KIND: &str = "Mac";
#[cfg(target_os = "windows")]
pub(super) const THIS_KIND: &str = "PC";

#[derive(Debug, Serialize)]
pub struct OutcomeText {
    pub title: String,
    pub body: String,
}

impl OutcomeText {
    pub(super) fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
        }
    }
}

/// Explains why the text did not arrive; `None` once delivered. `device` is the recipient's name,
/// `this_device` the name it knows this computer by.
pub fn problem(
    lang: Language,
    result: SendResult,
    device: &str,
    this_device: &str,
) -> Option<OutcomeText> {
    match lang {
        Language::ItIT => crate::i18n::it_it::lan_send::problem(result, device, this_device),
        Language::EnUS => crate::i18n::en_us::lan_send::problem(result, device, this_device),
        Language::ZhCN => crate::i18n::zh_cn::lan_send::problem(result, device, this_device),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANGUAGES: [Language; 3] = [Language::ItIT, Language::EnUS, Language::ZhCN];

    #[test]
    fn every_problem_is_explained_in_every_language() {
        use SendResult::*;
        for lang in LANGUAGES {
            assert!(problem(lang, Delivered, "A", "B").is_none());
            for result in [
                Offline,
                ReceiveOff,
                Refused,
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
            ] {
                let text = problem(lang, result, "A", "B").unwrap();
                assert!(
                    !text.title.is_empty() && !text.body.is_empty(),
                    "{result:?}"
                );
            }
        }
    }

    #[test]
    fn device_names_are_never_read_as_placeholders() {
        for lang in LANGUAGES {
            let text = problem(lang, SendResult::ReceiveOff, "{self} & {name}", "{0}").unwrap();
            assert!(text.title.contains("{self} & {name}"));
            assert!(text.body.contains("{self} & {name}") && text.body.contains("{0}"));
        }
    }
}
