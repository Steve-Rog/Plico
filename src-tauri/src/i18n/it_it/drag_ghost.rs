use crate::i18n::keys::DragGhostKey as Key;

/// Drag ghost type names, in Italian.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Link => "Link",
        Key::Color => "Colore",
        Key::Path => "Percorso",
        Key::Image => "Immagine",
        Key::Files => "File",
        Key::Text => "Testo",
    }
}
