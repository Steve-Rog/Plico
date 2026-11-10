use crate::i18n::keys::CommandKey as Key;

/// 返回美式英文 Tauri 命令错误根因文案。
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "The dragged source files no longer exist",
        Key::DragImageMissing => "The image file no longer exists",
        Key::DragTextEmpty => "Text content is empty",
        Key::ExternalUrlUnsupported => "Only links starting with http or https can be opened",
        Key::EditSensitiveMasked => {
            "This item is sensitive and masked: turn off masking of sensitive data in the settings to edit it"
        }
        Key::EditedTextEmpty => "The text cannot be empty",
        Key::LegacyMigrationFailed => {
            "Plico could not import your EcoPaste data. The original data was not touched: quit EcoPaste and open Plico again to retry."
        }
    }
}
