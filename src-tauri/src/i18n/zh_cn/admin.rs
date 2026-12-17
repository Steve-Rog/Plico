use crate::i18n::keys::AdminKey as Key;

/// "Run as administrator" text, in Simplified Chinese.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StaleTasksTitle => "删除 Plico 的管理员任务",
        Key::StaleTasksBody => {
            "仍有无需确认即可以管理员身份启动 Plico 的计划任务。请在“设置 › 通用 › 系统权限”中删除。"
        }
    }
}
