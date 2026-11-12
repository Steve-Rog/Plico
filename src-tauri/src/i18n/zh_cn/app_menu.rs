use crate::i18n::keys::AppMenuKey as Key;

/// Returns the macOS menu bar items in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::About => "关于 Plico",
        Key::Settings => "设置…",
        Key::Services => "服务",
        Key::Edit => "编辑",
        Key::Window => "窗口",
        Key::Hide => "隐藏 Plico",
        Key::HideOthers => "隐藏其他",
        Key::ShowAll => "全部显示",
        Key::Quit => "退出 Plico",
        Key::Undo => "撤销",
        Key::Redo => "重做",
        Key::Cut => "剪切",
        Key::Copy => "拷贝",
        Key::Paste => "粘贴",
        Key::SelectAll => "全选",
        Key::Minimize => "最小化",
        Key::Zoom => "缩放",
        Key::CloseWindow => "关闭",
    }
}
