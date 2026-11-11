pub use crate::i18n::keys::ClipboardMenuKey as Key;

use crate::settings::Language;

/// Text of the clipboard item context menu.
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::clipboard_menu::label(key),
        Language::EnUS => crate::i18n::en_us::clipboard_menu::label(key),
        Language::ItIT => crate::i18n::it_it::clipboard_menu::label(key),
    }
}
