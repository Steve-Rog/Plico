use crate::i18n::keys::AdminKey as Key;

/// "Run as administrator" text, in English.
pub fn label(key: Key) -> &'static str {
    match key {
        Key::StaleTasksTitle => "Remove Plico's administrator tasks",
        Key::StaleTasksBody => {
            "Tasks are left that start Plico as administrator without asking. Remove them in Preferences › Permissions."
        }
    }
}
