use crate::i18n::keys::UpdateKey as Key;

/// Self-update text, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::AvailableTitle => "Plico {version} 已发布",
        Key::AvailableBody => "选择“更新并重启”，或点击查看更新内容。",
        Key::AvailableBodyPlain => "可在 Plico 菜单或偏好设置中更新。",
        Key::InstallButton => "更新并重启",
        Key::FailedTitle => "Plico 更新失败",
        Key::FailedBody => "将打开版本页面，可手动安装。",
        Key::RejectedBody => "签名不匹配，更新已被丢弃。",
        Key::DownloadFailed => "下载中断，请检查网络连接",
        Key::SignatureInvalid => "更新的签名无效",
        Key::InstallFailed => "安装中断",
        Key::NoUpdate => "没有可用的更新",
        Key::UpToDateTitle => "Plico 已是最新版本",
        Key::UpToDateBody => "你使用的已是最新版本（{version}）。",
        Key::CheckFailedTitle => "检查更新失败",
        Key::CheckFailed => "无法连接 GitHub，请检查网络连接",
    }
}
