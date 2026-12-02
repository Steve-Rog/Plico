pub use crate::i18n::keys::UpdateKey as Key;

use crate::settings::Language;

/// Self-update text (system notification, install failures).
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::update::label(key),
        Language::EnUS => crate::i18n::en_us::update::label(key),
        Language::ItIT => crate::i18n::it_it::update::label(key),
    }
}
