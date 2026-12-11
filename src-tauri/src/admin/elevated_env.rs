//! Environment clean-up for an elevated Plico, before anything else runs.
//!
//! The no-prompt administrator tasks build the environment from the user's profile, and a UAC
//! launch inherits the caller's: in both, `HKCU\Environment` (writable by any process of the
//! user) reaches a process with administrator rights. Part of it decides which code that process
//! runs: the WebView2 loader reads `WEBVIEW2_*` (browser folder, extra browser arguments, user data
//! folder), user `PATH` entries feed DLL search and child process lookup, and a user `SystemRoot`
//! or `ProgramFiles` changes where `%SystemRoot%`-style registry paths point.
//!
//! An elevated process therefore keeps only an allow-list: every value of the system-only
//! environment block (machine `Path`, `SystemRoot`, `ProgramFiles`, ...) plus a few per-user
//! folder and identity names ([`USER_NAMES`]); everything else the caller or the user set goes
//! (`WEBVIEW2_*`, `SSLKEYLOGFILE`, .NET profiler and startup hooks, ...). DLL search is then limited
//! to the application and system folders. The changes reach the Win32 environment (the WebView2
//! loader, `GetEnvironmentVariable`, child processes), not a C runtime `getenv` copy made earlier:
//! C code reading them with `getenv` may still see the old values.

use std::ffi::OsString;

/// Per-user names kept from the current environment. The system-only block fills the first four
/// for no user (`SYSTEM`, the default profile, the Windows temp folder): those system values are
/// never applied.
const USER_NAMES: [&str; 12] = [
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "HOMESHARE",
    "LOGONSERVER",
    "USERDOMAIN",
    "USERDOMAIN_ROAMINGPROFILE",
];
/// Variables the WebView2 loader reads to pick the browser, its arguments and its data folder.
const WEBVIEW2_PREFIX: &str = "WEBVIEW2_";
const PATH_NAME: &str = "Path";

/// One change to the process environment.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum EnvChange {
    Set(OsString, OsString),
    Remove(OsString),
}

/// The changes that leave only the allow-list: every system variable that is not per-user is set
/// to its machine value, and every current variable that is neither a system one nor in
/// [`USER_NAMES`] goes. Without a system block (it could not be read) nothing can be told apart:
/// only `WEBVIEW2_*` and `Path` go, so user entries never stay in `Path`.
pub(super) fn plan_changes(
    current: &[(OsString, OsString)],
    system: &[(OsString, OsString)],
) -> Vec<EnvChange> {
    let is_user_name = |name: &OsString| {
        USER_NAMES
            .iter()
            .any(|user| name.eq_ignore_ascii_case(user))
    };
    let mut changes = Vec::new();

    for (name, value) in system {
        if is_user_name(name) {
            continue;
        }
        let unchanged = current.iter().any(|(current_name, current_value)| {
            current_name.eq_ignore_ascii_case(name) && current_value == value
        });
        if !unchanged {
            changes.push(EnvChange::Set(name.clone(), value.clone()));
        }
    }

    for (name, _) in current {
        // Hidden per-drive entries (`=C:`) cannot be removed by name and are not read by name.
        let settable = name
            .to_str()
            .is_some_and(|name| !name.is_empty() && !name.contains('='));
        let keep = if system.is_empty() {
            let webview2 = name
                .to_str()
                .and_then(|name| name.get(..WEBVIEW2_PREFIX.len()))
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(WEBVIEW2_PREFIX));
            !webview2 && !name.eq_ignore_ascii_case(PATH_NAME)
        } else {
            is_user_name(name)
                || system
                    .iter()
                    .any(|(system_name, _)| system_name.eq_ignore_ascii_case(name))
        };
        if settable && !keep {
            changes.push(EnvChange::Remove(name.clone()));
        }
    }

    changes
}

/// Splits an environment block (`name=value` strings, each NUL-terminated, then one more NUL) into
/// pairs. Entries that start with `=`, such as the per-drive `=C:=C:\` ones, are left out: such a
/// name cannot be set (`std::env::set_var` panics on it).
pub(super) fn parse_block(units: &[u16]) -> Vec<(OsString, OsString)> {
    let equals = u16::from(b'=');

    units
        .split(|unit| *unit == 0)
        .take_while(|entry| !entry.is_empty())
        .filter_map(|entry| {
            let separator = entry.iter().position(|unit| *unit == equals)?;
            if separator == 0 {
                return None;
            }
            Some((
                os_string(&entry[..separator]),
                os_string(&entry[separator + 1..]),
            ))
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn os_string(units: &[u16]) -> OsString {
    use std::os::windows::ffi::OsStringExt;

    OsString::from_wide(units)
}

#[cfg(not(target_os = "windows"))]
fn os_string(units: &[u16]) -> OsString {
    OsString::from(String::from_utf16_lossy(units))
}

/// Cleans the environment of an elevated process (see the module docs); does nothing when the
/// process is not elevated. Runs first in `run()`, before any thread, plugin or WebView2 starts,
/// and before the log exists, so failures are silent: without a system block `Path` is removed.
#[cfg(target_os = "windows")]
pub fn harden_elevated_process() {
    use windows::Win32::System::LibraryLoader::{
        SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
    };

    // A token that cannot be read is treated as elevated: the clean-up is harmless otherwise.
    if !super::process_elevation().unwrap_or(true) {
        return;
    }

    let current = std::env::vars_os().collect::<Vec<_>>();
    let system = system_environment().unwrap_or_default();
    for change in plan_changes(&current, &system) {
        match change {
            EnvChange::Set(name, value) => std::env::set_var(name, value),
            EnvChange::Remove(name) => std::env::remove_var(name),
        }
    }

    // SAFETY: plain flag argument; from now on LoadLibrary searches only the application folder,
    // System32 and folders added with AddDllDirectory, never `PATH` or the current folder.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) };
}

/// The system-only environment block: machine variables, no user's values.
#[cfg(target_os = "windows")]
fn system_environment() -> windows::core::Result<Vec<(OsString, OsString)>> {
    use windows::Win32::Foundation::{FALSE, HANDLE};
    use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};

    let mut block = std::ptr::null_mut();
    // SAFETY: with no token the block holds the system variables only; it is a sequence of
    // NUL-terminated UTF-16 strings ended by an empty one, read up to that end and then freed.
    unsafe {
        CreateEnvironmentBlock(&mut block, HANDLE::default(), FALSE)?;
        let start = block.cast::<u16>().cast_const();
        let mut len = 0;
        while *start.add(len) != 0 || *start.add(len + 1) != 0 {
            len += 1;
        }
        let vars = parse_block(std::slice::from_raw_parts(start, len + 2));
        let _ = DestroyEnvironmentBlock(block);
        Ok(vars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(items: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        items
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect()
    }

    fn block(entries: &[&str]) -> Vec<u16> {
        let mut units = Vec::new();
        for entry in entries {
            units.extend(entry.encode_utf16());
            units.push(0);
        }
        units.push(0);
        units
    }

    #[test]
    fn machine_values_replace_user_overrides() {
        let current = pairs(&[
            ("Path", r"C:\Windows\system32;C:\Users\u\evil"),
            ("SystemRoot", r"C:\Users\u\fake"),
            ("ProgramFiles", r"C:\Program Files"),
        ]);
        let system = pairs(&[
            ("Path", r"C:\Windows\system32"),
            ("SystemRoot", r"C:\Windows"),
            ("PROGRAMFILES", r"C:\Program Files"),
        ]);

        assert_eq!(
            plan_changes(&current, &system),
            vec![
                EnvChange::Set("Path".into(), r"C:\Windows\system32".into()),
                EnvChange::Set("SystemRoot".into(), r"C:\Windows".into()),
            ]
        );
    }

    #[test]
    fn per_user_values_stay() {
        let current = pairs(&[
            ("TEMP", r"C:\Users\u\AppData\Local\Temp"),
            ("USERNAME", "u"),
        ]);
        let system = pairs(&[
            ("TEMP", r"C:\Windows\TEMP"),
            ("TMP", r"C:\Windows\TEMP"),
            ("USERNAME", "SYSTEM"),
            ("UserProfile", r"C:\Users\Default"),
        ]);

        assert!(plan_changes(&current, &system).is_empty());
    }

    #[test]
    fn everything_outside_the_allow_list_is_removed() {
        let current = pairs(&[
            ("Path", r"C:\Windows\system32"),
            ("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", r"C:\Users\u\browser"),
            (
                "webview2_additional_browser_arguments",
                "--remote-debugging-port=9222",
            ),
            ("SSLKEYLOGFILE", r"C:\Users\u\keys.log"),
            ("COR_PROFILER_PATH", r"C:\Users\u\profiler.dll"),
            ("LocalAppData", r"C:\Users\u\AppData\Local"),
            ("=C:", r"C:\Windows"),
        ]);
        let system = pairs(&[("Path", r"C:\Windows\system32")]);

        assert_eq!(
            plan_changes(&current, &system),
            vec![
                EnvChange::Remove("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER".into()),
                EnvChange::Remove("webview2_additional_browser_arguments".into()),
                EnvChange::Remove("SSLKEYLOGFILE".into()),
                EnvChange::Remove("COR_PROFILER_PATH".into()),
            ]
        );
    }

    #[test]
    fn without_a_system_block_only_webview2_and_path_go() {
        let current = pairs(&[
            ("PATH", r"C:\Users\u\evil"),
            ("OS", "Windows_NT"),
            ("WebView2_User_Data_Folder", r"C:\Users\u\data"),
        ]);

        assert_eq!(
            plan_changes(&current, &[]),
            vec![
                EnvChange::Remove("PATH".into()),
                EnvChange::Remove("WebView2_User_Data_Folder".into()),
            ]
        );
    }

    #[test]
    fn parse_block_reads_pairs_and_skips_drive_entries() {
        let units = block(&[
            r"=C:=C:\Windows",
            r"Path=C:\Windows\system32;C:\Windows",
            "EMPTY=",
            "A=b=c",
        ]);

        assert_eq!(
            parse_block(&units),
            pairs(&[
                ("Path", r"C:\Windows\system32;C:\Windows"),
                ("EMPTY", ""),
                ("A", "b=c"),
            ])
        );
    }

    #[test]
    fn parse_block_of_an_empty_block_is_empty() {
        assert!(parse_block(&[0, 0]).is_empty());
    }

    /// The real system-only block on this machine: machine `Path`, real `SystemRoot`.
    #[cfg(target_os = "windows")]
    #[test]
    fn system_environment_has_machine_values() {
        let system = system_environment().unwrap();

        assert!(system
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("SystemRoot") && !value.is_empty()));
        assert!(system
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case(PATH_NAME)));
    }
}
