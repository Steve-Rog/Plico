use crate::i18n::keys::DragGhostKey as Key;

/// Drag ghost type names, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::Link => "链接",
        Key::Color => "颜色",
        Key::Path => "路径",
        Key::Image => "图片",
        Key::Files => "文件",
        Key::Text => "文本",
    }
}
