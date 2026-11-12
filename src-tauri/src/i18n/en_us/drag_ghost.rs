use crate::i18n::keys::DragGhostKey as Key;

/// Drag ghost type names, in American English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Link => "Link",
        Key::Color => "Color",
        Key::Path => "Path",
        Key::Image => "Image",
        Key::Files => "File",
        Key::Text => "Text",
    }
}
