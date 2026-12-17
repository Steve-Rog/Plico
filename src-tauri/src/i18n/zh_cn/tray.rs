use crate::i18n::keys::TrayKey as Key;

/// Tray menu text, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StartPasteStack => "开始粘贴队列",
        Key::EndPasteStack => "结束粘贴队列",
        Key::Preference => "偏好设置",
        Key::StartListening => "开启监听",
        Key::StopListening => "停止监听",
        Key::Website => "官方网站",
        Key::OpenSourceAddress => "开源地址",
        Key::Version => "版本",
        Key::InstallUpdate => "更新到 Plico",
        Key::Updating => "正在更新 Plico…",
        Key::CheckUpdates => "检查更新…",
        Key::CheckingUpdates => "正在检查更新…",
        Key::Relaunch => "重启应用",
        Key::Exit => "退出应用",
    }
}
