//! Settings persistence.
//!
//! - Location: `<app_data_dir>/config/settings.json` (dev/prod apart through `core::paths`'
//!   environment subfolder).
//! - Writing: first `settings.json.tmp`, then an atomic replace of the main file, so a power
//!   loss never leaves half a JSON.
//! - Missing fields: every `Settings` struct is `#[serde(default)]`, so new fields do not break
//!   older files.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use anyhow::Context;
use tauri::AppHandle;

use crate::core::{AppError, Result};

use super::model::{
    Language, Settings, WINDOW_OPEN_GROUP_PREFIX, WINDOW_OPEN_SELECTION_ALL,
    WINDOW_OPEN_SELECTION_PRESERVE,
};

const FILENAME: &str = "settings.json";

pub struct SettingsStore {
    path: RwLock<PathBuf>,
    current: RwLock<Settings>,
}

impl SettingsStore {
    pub fn new(app: &AppHandle) -> Result<Self> {
        let dir = crate::core::paths::config_dir(app)?;
        fs::create_dir_all(&dir).with_context(|| format!("failed to create dir at {dir:?}"))?;

        let path = dir.join(FILENAME);

        let current = match load_from_disk(&path) {
            Some(settings) => settings,
            None => {
                // A real first launch: the default language comes from the system locale and is
                // saved; later reads take the usual path.
                let settings = default_settings_with_system_locale();
                if let Err(err) = write_atomic(&path, &settings) {
                    log::warn!("persist first-run settings failed: {err}");
                }
                settings
            }
        };
        log::info!("settings store ready at {path:?}");

        Ok(Self {
            path: RwLock::new(path),
            current: RwLock::new(current),
        })
    }

    pub fn snapshot(&self) -> Settings {
        self.current.read().expect("settings poisoned").clone()
    }

    /// Restores the default settings, saves them and returns the new full snapshot.
    pub fn reset(&self) -> Result<Settings> {
        let next = default_settings_with_system_locale();

        let path = self.path();
        write_atomic(&path, &next)?;
        *self.current.write().expect("settings poisoned") = next.clone();
        Ok(next)
    }

    /// Deep-merges a JSON patch into the current settings, saves and returns the new snapshot.
    /// The patch must be an object; anything else ("replace everything") is refused.
    pub fn update(&self, patch: serde_json::Value) -> Result<Settings> {
        self.merge_patch(patch, false)
    }

    /// [`Self::update`] for the settings of a merge-imported backup: a backup saved before the
    /// Paste Stack may use its default keys for another shortcut, so those Paste Stack shortcuts
    /// are turned off instead of failing the import after its history was already merged.
    pub fn update_from_backup(&self, patch: serde_json::Value) -> Result<Settings> {
        self.merge_patch(patch, true)
    }

    fn merge_patch(&self, patch: serde_json::Value, free_conflicts: bool) -> Result<Settings> {
        if !patch.is_object() {
            return Err(AppError::Other(anyhow::anyhow!(
                "settings patch must be a JSON object"
            )));
        }

        let mut guard = self.current.write().expect("settings poisoned");

        let mut merged = serde_json::to_value(&*guard)
            .context("failed to serialize current settings for merge")?;
        deep_merge(&mut merged, patch);

        let mut next: Settings = serde_json::from_value(merged)
            .map_err(|err| AppError::Other(anyhow::anyhow!("invalid settings patch: {err}")))?;
        if free_conflicts {
            free_paste_stack_shortcut_conflicts(&mut next);
        }

        validate_settings(&next)?;

        let path = self.path();
        write_atomic(&path, &next)?;
        *guard = next.clone();
        Ok(next)
    }

    /// Replaces the current settings with a full settings file; for overwrite imports.
    pub fn replace_from_file(&self, path: &Path) -> Result<Settings> {
        let content =
            fs::read_to_string(path).with_context(|| format!("failed to read {path:?}"))?;
        let mut next: Settings = serde_json::from_str(&content)
            .map_err(|err| AppError::Other(anyhow::anyhow!("invalid settings file: {err}")))?;
        free_paste_stack_shortcut_conflicts(&mut next);

        validate_settings(&next)?;

        let path = self.path();
        write_atomic(&path, &next)?;
        *self.current.write().expect("settings poisoned") = next.clone();
        Ok(next)
    }

    /// After the data folder moves, rebinds the settings file and loads the settings from the
    /// new path.
    pub fn rebase(&self, app: &AppHandle) -> Result<Settings> {
        let dir = crate::core::paths::config_dir(app)?;
        fs::create_dir_all(&dir).with_context(|| format!("failed to create dir at {dir:?}"))?;
        let path = dir.join(FILENAME);
        let current = match load_from_disk(&path) {
            Some(settings) => settings,
            None => {
                let settings = default_settings_with_system_locale();
                write_atomic(&path, &settings)?;
                settings
            }
        };

        *self.path.write().expect("settings path poisoned") = path;
        *self.current.write().expect("settings poisoned") = current.clone();
        Ok(current)
    }

    fn path(&self) -> PathBuf {
        self.path.read().expect("settings path poisoned").clone()
    }
}

/// Builds the default settings, with the same system-language rule as the first launch.
fn default_settings_with_system_locale() -> Settings {
    let mut settings = Settings::default();
    if let Some(tag) = crate::i18n::system_locale() {
        settings.appearance.language = Language::from_system_locale(&tag);
        log::info!(
            "default settings language from locale {tag}: {:?}",
            settings.appearance.language
        );
    }
    settings
}

/// `None` means the main file does not exist (first launch), and the caller initializes defaults;
/// an IO / parse error is logged as a warning and returns `Settings::default()` in `Some`:
/// "the file exists but is broken", which must not count as a first launch that overrides the
/// system locale.
fn load_from_disk(path: &Path) -> Option<Settings> {
    if !path.exists() {
        return None;
    }

    match fs::read_to_string(path).and_then(|content| {
        serde_json::from_str::<Settings>(&content)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))
    }) {
        Ok(mut settings) => {
            free_paste_stack_shortcut_conflicts(&mut settings);
            Some(settings)
        }
        Err(err) => {
            log::warn!("settings file {path:?} unreadable, using defaults: {err}");
            Some(Settings::default())
        }
    }
}

/// Writes to a tmp file and renames it over the main file; a rename on the same file system is
/// atomic.
fn write_atomic(path: &Path, settings: &Settings) -> Result<()> {
    let json = serde_json::to_string_pretty(settings).context("failed to serialize settings")?;

    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)
            .with_context(|| format!("failed to create tmp settings at {tmp:?}"))?;
        file.write_all(json.as_bytes())
            .with_context(|| format!("failed to write tmp settings at {tmp:?}"))?;
        file.sync_all().ok();
    }
    fs::rename(&tmp, path)
        .with_context(|| format!("failed to promote tmp settings to {path:?}"))?;
    Ok(())
}

/// Checks constraints between settings, so an invalid configuration is never saved.
fn validate_settings(settings: &Settings) -> Result<()> {
    validate_window_open_group(&settings.clipboard.window.select_group_on_open)?;

    let shortcuts = &settings.shortcuts;
    for binding in [&shortcuts.paste_stack, &shortcuts.paste_stack_next] {
        if is_system_edit_shortcut(&normalize_shortcut_value(binding)) {
            return Err(AppError::Other(anyhow::anyhow!(crate::i18n::text(
                crate::i18n::commands::Key::PasteStackSystemShortcut
            ))));
        }
    }

    let mut seen: Vec<String> = Vec::new();
    for binding in [
        &shortcuts.open_clipboard,
        &shortcuts.open_preference,
        &shortcuts.paste_stack,
        &shortcuts.paste_stack_next,
    ] {
        let normalized = normalize_shortcut_value(binding);
        if normalized.is_empty() {
            continue;
        }

        if seen.contains(&normalized) {
            return Err(AppError::Other(anyhow::anyhow!(
                "global shortcuts must be unique"
            )));
        }
        seen.push(normalized);
    }

    Ok(())
}

/// The system cut / copy / paste keys, normalized: a Paste Stack shortcut on them would swallow
/// the real key everywhere while a stack runs, and Plico's own simulated ⌘V / Ctrl+V would fire
/// the paste-next shortcut again and paste the whole stack at once.
const SYSTEM_EDIT_SHORTCUTS: &[&str] = &[
    "command+c",
    "command+v",
    "command+x",
    "control+c",
    "control+v",
    "control+x",
    "ctrl+c",
    "ctrl+v",
    "ctrl+x",
    "cmdorctrl+c",
    "cmdorctrl+v",
    "cmdorctrl+x",
    "commandorcontrol+c",
    "commandorcontrol+v",
    "commandorcontrol+x",
    "super+c",
    "super+v",
    "super+x",
    "shift+insert",
    "control+insert",
    "ctrl+insert",
    "shift+delete",
];

/// Whether a normalized shortcut is one of the system cut / copy / paste keys.
fn is_system_edit_shortcut(normalized: &str) -> bool {
    SYSTEM_EDIT_SHORTCUTS.contains(&normalized)
}

/// A settings file saved before the Paste Stack gets its shortcuts from the defaults, and a user
/// may already use one of those keys for the shelf or Preferences. The older shortcut wins: the
/// Paste Stack one is turned off (empty), so loading never produces settings that
/// [`validate_settings`] would refuse on the next save.
fn free_paste_stack_shortcut_conflicts(settings: &mut Settings) {
    let shortcuts = &mut settings.shortcuts;
    let mut taken = vec![
        normalize_shortcut_value(&shortcuts.open_clipboard),
        normalize_shortcut_value(&shortcuts.open_preference),
    ];

    for binding in [&mut shortcuts.paste_stack, &mut shortcuts.paste_stack_next] {
        let normalized = normalize_shortcut_value(binding);
        if normalized.is_empty() {
            continue;
        }

        if taken.contains(&normalized) || is_system_edit_shortcut(&normalized) {
            log::warn!("paste stack shortcut {binding} already used, turned off");
            binding.clear();
            continue;
        }
        taken.push(normalized);
    }
}

/// Checks the encoded pinboard selected when the shelf opens, so an invalid value is never saved.
fn validate_window_open_group(value: &str) -> Result<()> {
    if value == WINDOW_OPEN_SELECTION_PRESERVE || value == WINDOW_OPEN_SELECTION_ALL {
        return Ok(());
    }

    let Some(group_id) = value.strip_prefix(WINDOW_OPEN_GROUP_PREFIX) else {
        return Err(AppError::Other(anyhow::anyhow!(
            "open group selection is invalid"
        )));
    };

    if group_id.trim().is_empty() {
        return Err(AppError::Other(anyhow::anyhow!(
            "open group selection is invalid"
        )));
    }

    Ok(())
}

/// Normalizes a shortcut literal so the cross-field check ignores case and extra spaces.
fn normalize_shortcut_value(value: &str) -> String {
    value
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("+")
}

fn deep_merge(base: &mut serde_json::Value, patch: serde_json::Value) {
    match (base, patch) {
        (serde_json::Value::Object(base_map), serde_json::Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                match base_map.get_mut(&k) {
                    Some(existing) if existing.is_object() && v.is_object() => {
                        deep_merge(existing, v);
                    }
                    _ => {
                        base_map.insert(k, v);
                    }
                }
            }
        }
        (slot, patch) => {
            *slot = patch;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_merge_overrides_leaves_and_recurses_objects() {
        let mut base = serde_json::json!({
            "general": {"autoStart": false, "trayIcon": true},
            "clipboard": {"history": {"maxCount": 0}},
        });
        let patch = serde_json::json!({
            "general": {"autoStart": true},
            "clipboard": {"history": {"maxCount": 500}},
        });
        deep_merge(&mut base, patch);
        assert_eq!(
            base,
            serde_json::json!({
                "general": {"autoStart": true, "trayIcon": true},
                "clipboard": {"history": {"maxCount": 500}},
            })
        );
    }

    #[test]
    fn deep_merge_replaces_arrays_wholesale() {
        let mut base = serde_json::json!({"itemActions": ["copy", "star", "delete"]});
        let patch = serde_json::json!({"itemActions": ["copy", "pastePlain"]});
        deep_merge(&mut base, patch);
        assert_eq!(
            base,
            serde_json::json!({"itemActions": ["copy", "pastePlain"]})
        );
    }

    #[test]
    fn validate_settings_rejects_duplicate_global_shortcuts() {
        let mut settings = Settings::default();
        settings.shortcuts.open_preference = settings.shortcuts.open_clipboard.clone();

        assert!(validate_settings(&settings).is_err());
    }

    #[test]
    fn validate_settings_rejects_a_paste_stack_shortcut_taken_by_another() {
        let mut settings = Settings::default();
        settings.shortcuts.paste_stack_next = settings.shortcuts.open_clipboard.to_lowercase();

        assert!(validate_settings(&settings).is_err());
    }

    #[test]
    fn settings_saved_before_the_paste_stack_get_its_default_shortcuts() {
        let saved = r#"{"shortcuts": {"openClipboard": "Alt+V", "openPreference": "Alt+P",
                                      "winV": true}}"#;
        let parsed: Settings = serde_json::from_str(saved).unwrap();

        assert_eq!(parsed.shortcuts.open_clipboard, "Alt+V");
        assert_eq!(parsed.shortcuts.open_preference, "Alt+P");
        assert!(parsed.shortcuts.win_v);
        assert_eq!(parsed.shortcuts.paste_stack, "Alt+Shift+C");
        assert_eq!(parsed.shortcuts.paste_stack_next, "Alt+Shift+N");
        assert!(validate_settings(&parsed).is_ok());
    }

    #[test]
    fn an_old_shortcut_on_the_paste_stack_keys_turns_the_stack_one_off() {
        let saved = r#"{"shortcuts": {"openClipboard": "Alt+Shift+N"}}"#;
        let mut parsed: Settings = serde_json::from_str(saved).unwrap();

        free_paste_stack_shortcut_conflicts(&mut parsed);

        assert_eq!(parsed.shortcuts.open_clipboard, "Alt+Shift+N");
        assert_eq!(parsed.shortcuts.paste_stack, "Alt+Shift+C");
        assert_eq!(parsed.shortcuts.paste_stack_next, "");
        assert!(validate_settings(&parsed).is_ok());
    }

    #[test]
    fn the_system_paste_keys_cannot_drive_the_paste_stack() {
        let mut settings = Settings::default();
        settings.shortcuts.paste_stack_next = "Command+V".to_owned();
        assert!(validate_settings(&settings).is_err());

        settings.shortcuts.paste_stack_next = "Shift+Insert".to_owned();
        free_paste_stack_shortcut_conflicts(&mut settings);
        assert_eq!(settings.shortcuts.paste_stack_next, "");
    }

    #[test]
    fn an_old_backup_on_the_paste_stack_keys_merges_with_the_stack_shortcut_off() {
        let current = Settings::default();
        let mut merged = serde_json::to_value(&current).unwrap();
        deep_merge(
            &mut merged,
            serde_json::json!({"shortcuts": {"openPreference": "Alt+Shift+C"}}),
        );
        let mut next: Settings = serde_json::from_value(merged).unwrap();

        assert!(
            validate_settings(&next).is_err(),
            "strict update refuses it"
        );
        free_paste_stack_shortcut_conflicts(&mut next);

        assert_eq!(next.shortcuts.open_preference, "Alt+Shift+C");
        assert_eq!(next.shortcuts.paste_stack, "");
        assert!(validate_settings(&next).is_ok());
    }

    #[test]
    fn validate_settings_allows_empty_global_shortcuts() {
        let mut settings = Settings::default();
        settings.shortcuts.open_preference = String::new();

        assert!(validate_settings(&settings).is_ok());
    }

    #[test]
    fn saved_shortcut_and_copy_sound_survive_new_defaults() {
        let saved = r#"{"shortcuts": {"openClipboard": "Alt+C"},
                        "clipboard": {"feedback": {"copySound": false}}}"#;
        let parsed: Settings = serde_json::from_str(saved).unwrap();

        assert_eq!(parsed.shortcuts.open_clipboard, "Alt+C");
        assert!(!parsed.clipboard.feedback.copy_sound);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let partial = r#"{"general": {"autoStart": true}}"#;
        let parsed: Settings = serde_json::from_str(partial).unwrap();
        assert!(parsed.general.auto_start);
        assert!(!parsed.general.run_as_admin);
        assert!(parsed.general.tray_icon, "default kept");
        assert_eq!(parsed.shortcuts.open_clipboard, "Alt+Shift+V");
        assert!(
            parsed.clipboard.feedback.copy_sound,
            "copy sound on by default"
        );
        assert_eq!(
            parsed.update.frequency,
            crate::settings::UpdateFrequency::Daily
        );
        assert_eq!(
            parsed.clipboard.content.sort,
            crate::db::models::ClipboardItemSort::UpdatedAt
        );
        assert!(!parsed.clipboard.content.copy_then_hide_window);
        assert!(
            parsed
                .clipboard
                .content
                .delete_favorite_items_only_in_favorite_group
        );
        assert!(!parsed.clipboard.content.delete_favorite_items);
        assert!(parsed.clipboard.content.delete_favorite_confirm);
        assert!(!parsed.clipboard.content.delete_pinned_items);
        assert!(parsed.clipboard.content.delete_pinned_confirm);
        assert!(
            parsed.clipboard.content.update_on_reuse,
            "a pasted item moves to the front"
        );
        assert!(
            !parsed.clipboard.content.delete_confirm,
            "delete at once, undo with Ctrl+Z"
        );
        assert_eq!(parsed.clipboard.history.cleanup_interval_hours, 0);
        assert!(parsed.clipboard.window.scroll_to_top_on_open);
        assert_eq!(
            parsed.clipboard.window.select_range_on_open,
            crate::settings::WindowOpenRangeSelection::Preserve
        );
        assert_eq!(
            parsed.clipboard.window.select_category_on_open,
            crate::settings::WindowOpenCategorySelection::Preserve
        );
        assert_eq!(
            parsed.clipboard.window.select_group_on_open,
            crate::settings::WINDOW_OPEN_SELECTION_PRESERVE
        );
    }

    #[test]
    fn validate_settings_rejects_invalid_open_group_selection() {
        let mut settings = Settings::default();
        settings.clipboard.window.select_group_on_open = "invalid".to_owned();

        assert!(validate_settings(&settings).is_err());
    }
}
