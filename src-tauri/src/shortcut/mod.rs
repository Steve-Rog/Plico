//! Global shortcuts: Rust registers them; Preferences changes trigger a new registration through
//! `update_settings`.
//!
//! The configuration is `settings::Shortcuts`. This module only does the OS registration:
//! `paste_plain`
//! is an in-window interaction (frontend `useKeyPress`), not handled here.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::core::{AppError, Result};
use crate::settings::{SettingsStore, Shortcuts};
use crate::window::{self, CLIPBOARD_WINDOW_LABEL, PREFERENCE_WINDOW_LABEL};

#[cfg(target_os = "windows")]
mod win_v;

pub const CONFLICT_EVENT: &str = "shortcut://conflict";
const RESUME_DEBOUNCE: Duration = Duration::from_millis(160);

#[derive(Debug, Clone, Serialize)]
pub struct ShortcutConflict {
    pub action: &'static str,
    pub binding: String,
    pub reason: String,
}

#[derive(Default)]
pub struct ShortcutManager {
    active: Mutex<Vec<(&'static str, Shortcut)>>,
    pause: Mutex<ShortcutPause>,
    /// One registration round at a time: a Paste Stack start / stop, a settings save and a
    /// delayed resume may run on different threads. Only taken off the main thread after setup
    /// (registration waits for the main thread).
    apply_lock: Mutex<()>,
}

#[derive(Default)]
struct ShortcutPause {
    resume_epoch: u64,
    suspend_count: usize,
}

impl ShortcutPause {
    /// Records a pause request and returns whether the registered shortcuts must actually be
    /// unregistered.
    fn suspend(&mut self) -> bool {
        self.resume_epoch += 1;
        self.suspend_count += 1;

        self.suspend_count == 1
    }

    /// Releases a pause request; `None` means there was no pause to release.
    fn resume(&mut self) -> Option<bool> {
        if self.suspend_count == 0 {
            return None;
        }

        self.suspend_count -= 1;

        Some(self.suspend_count == 0)
    }

    /// Starts a new resume generation, which invalidates older delayed resume tasks.
    fn next_resume_epoch(&mut self) -> u64 {
        self.resume_epoch += 1;
        self.resume_epoch
    }

    /// Whether a delayed resume task is still valid for the current pause state.
    fn allows_resume(&self, epoch: u64) -> bool {
        self.resume_epoch == epoch && self.suspend_count == 0
    }

    /// Whether the global shortcuts are paused.
    fn suspended(&self) -> bool {
        self.suspend_count > 0
    }
}

pub fn init(app: &AppHandle, shortcuts: &Shortcuts) -> Result<()> {
    app.manage(ShortcutManager::default());
    apply(app, shortcuts)
}

/// Pauses every registered global shortcut, so old bindings do not fire while a new one is
/// recorded.
pub fn suspend(app: &AppHandle) -> Result<()> {
    let manager = app.state::<ShortcutManager>();
    let should_unregister = {
        let mut pause = manager.pause.lock().expect("shortcut state poisoned");
        pause.suspend()
    };

    if should_unregister {
        let _round = manager.apply_lock.lock().expect("shortcut state poisoned");
        unregister_active(app)?;
    }

    Ok(())
}

/// Releases one pause; the shortcuts are registered again from the latest settings only when
/// every recorder is done.
pub fn resume(app: &AppHandle) -> Result<()> {
    let manager = app.state::<ShortcutManager>();
    let should_schedule = {
        let mut pause = manager.pause.lock().expect("shortcut state poisoned");

        match pause.resume() {
            Some(should_schedule) => should_schedule,
            None => {
                log::warn!("resume global shortcuts called without active suspend");

                return Ok(());
            }
        }
    };

    if should_schedule {
        schedule_resume(app);
    }

    Ok(())
}

/// Full replace: unregister the previous round, then register each new entry. A failure only
/// emits, the others go on.
pub fn apply(app: &AppHandle, shortcuts: &Shortcuts) -> Result<()> {
    let manager = app.state::<ShortcutManager>();
    let _round = manager.apply_lock.lock().expect("shortcut state poisoned");

    unregister_active(app)?;

    if is_suspended(app) {
        return Ok(());
    }

    let mut desired: Vec<(&'static str, &str)> = vec![
        ("open_clipboard", &shortcuts.open_clipboard),
        ("open_preference", &shortcuts.open_preference),
        ("paste_stack", &shortcuts.paste_stack),
    ];
    // Only while a stack runs, so the keys are free in every app the rest of the time.
    if crate::paste_stack::is_active(app) {
        desired.push(("paste_stack_next", &shortcuts.paste_stack_next));
    }

    #[cfg(target_os = "windows")]
    win_v::set_enabled(app, shortcuts.win_v);

    let mut active = Vec::new();
    for (action, binding) in desired {
        if binding.trim().is_empty() {
            continue;
        }
        match register_one(app, action, binding) {
            Ok(shortcut) => active.push((action, shortcut)),
            Err(err) => {
                log::warn!("register shortcut {action}={binding} failed: {err}");
                let _ = app.emit(
                    CONFLICT_EVENT,
                    ShortcutConflict {
                        action,
                        binding: binding.into(),
                        reason: err.to_string(),
                    },
                );
            }
        }
    }

    *app.state::<ShortcutManager>()
        .active
        .lock()
        .expect("shortcut state poisoned") = active;
    Ok(())
}

/// Whether some recorder still holds a global shortcut pause.
fn is_suspended(app: &AppHandle) -> bool {
    app.state::<ShortcutManager>()
        .pause
        .lock()
        .expect("shortcut state poisoned")
        .suspended()
}

/// Resumes the global shortcuts after a delay; if the user moves straight to another recorder,
/// its new suspend cancels this resume.
fn schedule_resume(app: &AppHandle) {
    let app = app.clone();
    let epoch = {
        let manager = app.state::<ShortcutManager>();
        let mut pause = manager.pause.lock().expect("shortcut state poisoned");
        pause.next_resume_epoch()
    };

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RESUME_DEBOUNCE).await;

        if !should_run_scheduled_resume(&app, epoch) {
            return;
        }

        let settings = app.state::<SettingsStore>().snapshot();
        if let Err(err) = apply(&app, &settings.shortcuts) {
            log::warn!("resume delayed global shortcuts failed: {err}");
        }
    });
}

/// A delayed resume may run only in the same resume generation and with a pause count of 0.
fn should_run_scheduled_resume(app: &AppHandle, epoch: u64) -> bool {
    let manager = app.state::<ShortcutManager>();
    let pause = manager.pause.lock().expect("shortcut state poisoned");

    pause.allows_resume(epoch)
}

/// Unregisters every shortcut of the current round and clears the internal active state.
fn unregister_active(app: &AppHandle) -> Result<()> {
    let plugin = app.global_shortcut();
    let manager = app.state::<ShortcutManager>();

    let previous = {
        let mut guard = manager.active.lock().expect("shortcut state poisoned");
        std::mem::take(&mut *guard)
    };
    for (_, shortcut) in &previous {
        if let Err(err) = plugin.unregister(*shortcut) {
            log::warn!("unregister previous shortcut failed: {err:?}");
        }
    }

    Ok(())
}

fn register_one(app: &AppHandle, action: &'static str, binding: &str) -> Result<Shortcut> {
    let plugin = app.global_shortcut();
    let shortcut: Shortcut = binding
        .parse()
        .map_err(|err| AppError::Other(anyhow::anyhow!("parse shortcut {binding}: {err}")))?;

    if plugin.is_registered(shortcut) {
        plugin
            .unregister(shortcut)
            .map_err(|err| AppError::Other(anyhow::anyhow!(err)))?;
    }

    plugin
        .on_shortcut(shortcut, move |app, _scut, event| {
            handle_event(app, action, event);
        })
        .map_err(|err| AppError::Other(anyhow::anyhow!(err)))?;
    Ok(shortcut)
}

fn handle_event(app: &AppHandle, action: &'static str, event: ShortcutEvent) {
    // Fire once on Pressed (Released is the key going up), or a toggle would run on press and on
    // release and bounce.
    if !matches!(event.state(), ShortcutState::Pressed) {
        return;
    }
    match action {
        "paste_stack" => {
            // Windows: Alt+Shift+C ate its letter; the app being copied from must not open its
            // menu bar on the Alt release.
            crate::keystroke::mask_alt_menu();

            // Off the shortcut callback: starting or ending a stack registers shortcuts again.
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = crate::paste_stack::toggle(&app) {
                    log::warn!("toggle paste stack via shortcut failed: {err}");
                }
            });
            return;
        }
        "paste_stack_next" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = crate::paste_stack::paste_next(&app).await {
                    log::warn!("paste next stack item failed: {err}");
                }
            });
            return;
        }
        _ => {}
    }

    let label = match action {
        "open_clipboard" => CLIPBOARD_WINDOW_LABEL,
        "open_preference" => PREFERENCE_WINDOW_LABEL,
        _ => return,
    };
    if let Err(err) = window::toggle_window(app, label) {
        log::warn!("toggle window via shortcut {action} failed: {err}");
    }
}
