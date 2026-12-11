pub use crate::i18n::keys::AdminKey as Key;

use crate::settings::Language;

/// "Run as administrator" text shown by Rust (the stale tasks notification).
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::admin::label(key),
        Language::EnUS => crate::i18n::en_us::admin::label(key),
        Language::ItIT => crate::i18n::it_it::admin::label(key),
    }
}
