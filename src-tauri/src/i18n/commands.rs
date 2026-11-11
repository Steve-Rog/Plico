pub use crate::i18n::keys::CommandKey as Key;

use crate::settings::Language;

/// User-facing causes of Tauri command errors.
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::commands::label(key),
        Language::EnUS => crate::i18n::en_us::commands::label(key),
        Language::ItIT => crate::i18n::it_it::commands::label(key),
    }
}
