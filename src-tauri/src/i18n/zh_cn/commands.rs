use crate::i18n::keys::CommandKey as Key;

/// 返回简体中文 Tauri 命令错误根因文案。
pub fn label(key: Key) -> &'static str {
    match key {
        Key::DragSourceFilesMissing => "拖拽源文件已不存在",
        Key::DragImageMissing => "图片文件已不存在",
        Key::DragTextEmpty => "文本内容为空",
        Key::ExternalUrlUnsupported => "只能打开 http 或 https 开头的链接",
        Key::EditSensitiveMasked => {
            "此条目为敏感内容且已遮蔽：请在设置中关闭敏感数据遮蔽后再编辑"
        }
        Key::EditedTextEmpty => "文本不能为空",
        Key::LegacyMigrationFailed => {
            "Plico 无法导入 EcoPaste 的数据。原有数据未被改动：请退出 EcoPaste 后重新打开 Plico 重试。"
        }
    }
}
