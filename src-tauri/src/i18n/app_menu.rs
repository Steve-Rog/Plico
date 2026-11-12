pub use crate::i18n::keys::AppMenuKey as Key;

use crate::settings::Language;

/// Text of the macOS menu bar, in the wording macOS uses for the same items.
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::app_menu::label(key),
        Language::EnUS => crate::i18n::en_us::app_menu::label(key),
        Language::ItIT => crate::i18n::it_it::app_menu::label(key),
    }
}
