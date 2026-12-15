#[cfg(target_os = "windows")]
pub mod com;
pub mod error;
pub mod fs;
pub mod legacy_import;
pub mod legacy_migration;
pub mod panic_log;
pub mod paths;
pub mod prevent_default;
pub mod startup_error;
pub mod sync;
#[cfg(target_os = "windows")]
pub mod win_hook;
#[cfg(target_os = "windows")]
pub mod windows_args;

pub use error::{AppError, Result};

/// Bundle identifier; must match `identifier` in `tauri.conf.json` (checked by a test).
/// Code that runs before Tauri resolves paths (Windows elevated relaunch) derives the data dir
/// from it.
#[cfg(any(target_os = "windows", test))]
pub const APP_IDENTIFIER: &str = "app.plico";

#[cfg(test)]
mod tests {
    #[test]
    fn identifier_matches_tauri_configs() {
        for config in [
            include_str!("../../tauri.conf.json"),
            include_str!("../../tauri.macos.conf.json"),
            include_str!("../../tauri.windows.conf.json"),
        ] {
            let json: serde_json::Value = serde_json::from_str(config).unwrap();
            assert_eq!(json["identifier"], super::APP_IDENTIFIER);
        }
    }
}
