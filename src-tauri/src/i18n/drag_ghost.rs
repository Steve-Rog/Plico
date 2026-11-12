pub use crate::i18n::keys::DragGhostKey as Key;

use crate::settings::Language;

/// Type name shown on the card that follows the pointer during a drag.
pub fn label(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::ZhCN => crate::i18n::zh_cn::drag_ghost::label(key),
        Language::EnUS => crate::i18n::en_us::drag_ghost::label(key),
        Language::ItIT => crate::i18n::it_it::drag_ghost::label(key),
    }
}
