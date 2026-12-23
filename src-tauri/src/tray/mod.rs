//! System tray, in Rust.
//!
//! - macOS: `assets/tray-mac.ico`, a Tauri resource, the black template glyph the menu bar
//!   tints. Windows: the colored glyph per taskbar theme and display scale, compiled in (see
//!   [`windows_icon`]).
//! - Menu text is translated and follows `Appearance.language` live (see [`crate::i18n::tray`]).
//! - While an update can be installed the icon carries a dot (see [`badge`]) and the tooltip
//!   names the new version; both follow [`crate::update_notice::available`] on every menu refresh.
//! - With no update found and checks on, "Check for updates" asks GitHub at once; the answer
//!   comes as a system notification.
//! - A left click (macOS) or a right click (Windows) opens the panel of
//!   [`crate::window::tray_panel`]. The menu stays on the macOS right click; on Windows it opens
//!   only when the panel cannot.
//! - Visibility follows `General.tray_icon`; after a language, visibility or update check change
//!   `commands/settings.rs` calls [`apply`].

mod badge;
#[cfg(target_os = "macos")]
mod mac_dot;
#[cfg(target_os = "windows")]
mod windows_icon;

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Context;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "macos")]
use tauri::path::BaseDirectory;
use tauri::tray::TrayIconBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize};
use tauri_plugin_opener::OpenerExt;

use crate::clipboard::pause::{self, PauseLength};
use crate::clipboard::WatcherPause;
use crate::core::Result;
use crate::i18n::tray as tray_i18n;
use crate::i18n::tray::Key;
use crate::settings::{Language, Settings};
use crate::window::{self, tray_panel, CLIPBOARD_WINDOW_LABEL, PREFERENCE_WINDOW_LABEL};

const TRAY_ID: &str = "app-tray";
const GITHUB_URL: &str = "https://github.com/Steve-Rog/Plico";
const WEBSITE_URL: &str = "https://plico-site.vercel.app/";
const WEBSITE_URL_IT: &str = "https://plico-site.vercel.app/it/";

const MENU_PREFERENCE: &str = "tray::preference";
const MENU_PASTE_STACK: &str = "tray::paste_stack";
const MENU_TOGGLE_LISTEN: &str = "tray::toggle_listen";
const MENU_WEBSITE: &str = "tray::website";
const MENU_OPEN_SOURCE: &str = "tray::open_source";
const MENU_RELAUNCH: &str = "tray::relaunch";
const MENU_EXIT: &str = "tray::exit";
const MENU_INSTALL_UPDATE: &str = "tray::install_update";
const MENU_CHECK_UPDATE: &str = "tray::check_update";

/// Whether the icon on screen carries the update dot. Read and written on the main thread only,
/// where every icon swap runs, so the dot and the Windows theme swaps cannot interleave.
static BADGED: AtomicBool = AtomicBool::new(false);

pub fn init(app: &AppHandle, settings: &Settings) -> Result<()> {
    let lang = settings.appearance.language;
    let version = app.package_info().version.to_string();
    let paused = app
        .try_state::<WatcherPause>()
        .map(|s| s.is_user_paused())
        .unwrap_or(false);

    let icon = load_icon(app, false)?;
    let menu = build_menu(app, lang, &version, paused, false)?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .show_menu_on_left_click(false)
        .tooltip(tooltip(lang, &version, None))
        .menu(&menu)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            handle_panel_click(tray.app_handle(), &event);

            // On Windows a left click shows the shelf.
            #[cfg(target_os = "windows")]
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle().clone();
                if let Err(err) = window::show_window(&app, CLIPBOARD_WINDOW_LABEL) {
                    log::error!("tray left-click show main failed: {err:?}");
                }
            }
        })
        .build(app)
        .context("build tray icon failed")?;

    #[cfg(target_os = "windows")]
    if let Err(err) = tray.with_inner_tray_icon(|inner| inner.set_show_menu_on_right_click(false)) {
        log::warn!("detach the tray menu from the right click failed: {err}");
    }

    if let Err(err) = tray.set_visible(settings.general.tray_icon) {
        log::warn!("tray set_visible on init failed: {err}");
    }

    #[cfg(target_os = "windows")]
    windows_icon::watch(app);

    Ok(())
}

/// Updates the menu and visibility from the latest settings: a language change rebuilds the
/// menu, a visibility change calls set_visible.
pub fn apply(app: &AppHandle, settings: &Settings) -> Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let version = app.package_info().version.to_string();
    let paused = app
        .try_state::<WatcherPause>()
        .map(|s| s.is_user_paused())
        .unwrap_or(false);
    let menu = build_menu(
        app,
        settings.appearance.language,
        &version,
        paused,
        crate::paste_stack::is_active(app),
    )?;
    tray.set_menu(Some(menu)).context("tray set_menu failed")?;
    sync_update_badge(app, settings.appearance.language);
    tray.set_visible(settings.general.tray_icon)
        .context("tray set_visible failed")?;
    Ok(())
}

/// Rebuilds the menu without touching visibility, used after "stop / start watching" to refresh
/// the labels.
fn rebuild_menu(app: &AppHandle) -> Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let lang = current_language(app);
    let version = app.package_info().version.to_string();
    let paused = app
        .try_state::<WatcherPause>()
        .map(|s| s.is_user_paused())
        .unwrap_or(false);
    let menu = build_menu(
        app,
        lang,
        &version,
        paused,
        crate::paste_stack::is_active(app),
    )?;
    tray.set_menu(Some(menu)).context("tray set_menu failed")?;
    sync_update_badge(app, lang);
    Ok(())
}

/// Rebuilds the menu so its labels follow a state change made elsewhere (the Paste Stack).
pub fn refresh(app: &AppHandle) {
    if let Err(err) = rebuild_menu(app) {
        log::warn!("rebuild tray menu failed: {err}");
    }
}

/// Shows or hides the update dot and the update tooltip so they match
/// [`crate::update_notice::available`], on the main thread (see [`BADGED`]).
fn sync_update_badge(app: &AppHandle, lang: Language) {
    let main_app = app.clone();
    if let Err(err) = app.run_on_main_thread(move || sync_update_badge_now(&main_app, lang)) {
        log::warn!("schedule tray update dot failed: {err}");
    }
}

/// [`sync_update_badge`] on the main thread. The icon is swapped only when the dot changes; a
/// failed swap leaves [`BADGED`] as it was, so the next refresh tries again.
fn sync_update_badge_now(app: &AppHandle, lang: Language) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let update = crate::update_notice::available(app);
    let version = app.package_info().version.to_string();
    if let Err(err) = tray.set_tooltip(Some(tooltip(lang, &version, update.as_ref()))) {
        log::warn!("tray set_tooltip failed: {err}");
    }

    let wanted = update.is_some();
    if BADGED.load(Ordering::Relaxed) == wanted {
        return;
    }
    let swapped = load_icon(app, wanted).and_then(|icon| {
        // One call: a separate set_icon would drop the template flag for a frame (macOS).
        tray.set_icon_with_as_template(Some(icon), cfg!(target_os = "macos"))
            .context("tray set_icon")?;
        #[cfg(target_os = "macos")]
        mac_dot::show(&tray, wanted)?;
        Ok(())
    });
    match swapped {
        Ok(()) => BADGED.store(wanted, Ordering::Relaxed),
        Err(err) => log::warn!("tray update dot swap failed: {err:?}"),
    }
}

/// The tray tooltip: the running version, or the version that can be installed.
fn tooltip(
    lang: Language,
    version: &str,
    update: Option<&crate::update_notice::AvailableUpdate>,
) -> String {
    match update {
        Some(update) => crate::i18n::update::label(lang, crate::i18n::update::Key::AvailableTitle)
            .replace("{version}", &update.version),
        None => format!("Plico v{version}"),
    }
}

/// `icon` with the update dot (or only its hole, `fill: None`) when `dot`; a non-square icon is
/// returned as is.
fn with_update_badge(icon: Image<'static>, dot: bool, fill: Option<[u8; 3]>) -> Image<'static> {
    if !dot || icon.width() != icon.height() {
        return icon;
    }
    let rgba = badge::with_dot(icon.rgba(), icon.width(), fill);
    Image::new_owned(rgba, icon.width(), icon.height())
}

/// The template glyph (black, the menu bar tints it), with the hole for the update dot when one
/// is due ([`mac_dot`] lays the orange dot over it).
#[cfg(target_os = "macos")]
fn load_icon(app: &AppHandle, dot: bool) -> Result<Image<'static>> {
    let relative = "assets/tray-mac.ico";
    let path = app
        .path()
        .resolve(relative, BaseDirectory::Resource)
        .with_context(|| format!("resolve tray icon resource {relative}"))?;
    let icon = Image::from_path(&path).with_context(|| format!("load tray icon from {path:?}"))?;
    Ok(with_update_badge(icon, dot, None))
}

#[cfg(target_os = "windows")]
fn load_icon(_app: &AppHandle, dot: bool) -> Result<Image<'static>> {
    windows_icon::current_icon(dot)
}

fn build_menu(
    app: &AppHandle,
    lang: Language,
    version: &str,
    paused: bool,
    paste_stack_active: bool,
) -> Result<Menu<tauri::Wry>> {
    let preference = MenuItem::with_id(
        app,
        MENU_PREFERENCE,
        tray_i18n::label(lang, Key::Preference),
        true,
        None::<&str>,
    )
    .context("build preference menu item")?;
    let paste_stack = MenuItem::with_id(
        app,
        MENU_PASTE_STACK,
        tray_i18n::label(
            lang,
            if paste_stack_active {
                Key::EndPasteStack
            } else {
                Key::StartPasteStack
            },
        ),
        true,
        None::<&str>,
    )
    .context("build paste stack menu item")?;
    let toggle_listen = MenuItem::with_id(
        app,
        MENU_TOGGLE_LISTEN,
        tray_i18n::label(
            lang,
            if paused {
                Key::StartListening
            } else {
                Key::StopListening
            },
        ),
        true,
        None::<&str>,
    )
    .context("build toggle_listen menu item")?;
    let website = MenuItem::with_id(
        app,
        MENU_WEBSITE,
        tray_i18n::label(lang, Key::Website),
        true,
        None::<&str>,
    )
    .context("build website menu item")?;
    let open_source = MenuItem::with_id(
        app,
        MENU_OPEN_SOURCE,
        tray_i18n::label(lang, Key::OpenSourceAddress),
        true,
        None::<&str>,
    )
    .context("build open_source menu item")?;
    let version_item = MenuItem::with_id(
        app,
        "tray::version",
        format!("{} {}", tray_i18n::label(lang, Key::Version), version),
        false,
        None::<&str>,
    )
    .context("build version menu item")?;
    let relaunch = MenuItem::with_id(
        app,
        MENU_RELAUNCH,
        tray_i18n::label(lang, Key::Relaunch),
        true,
        None::<&str>,
    )
    .context("build relaunch menu item")?;
    let exit = MenuItem::with_id(
        app,
        MENU_EXIT,
        tray_i18n::label(lang, Key::Exit),
        true,
        None::<&str>,
    )
    .context("build exit menu item")?;
    let installing = crate::update_notice::is_installing(app);
    let download_update = crate::update_notice::available(app)
        .map(|update| {
            let label = if installing {
                tray_i18n::label(lang, Key::Updating).to_owned()
            } else {
                format!(
                    "{} {}",
                    tray_i18n::label(lang, Key::InstallUpdate),
                    update.version
                )
            };
            MenuItem::with_id(app, MENU_INSTALL_UPDATE, label, !installing, None::<&str>)
                .context("build install update menu item")
        })
        .transpose()?;
    // With no update found yet, the same place offers a check (only while checks are on).
    let check_update = (download_update.is_none() && crate::update_notice::check_updates_on(app))
        .then(|| {
            let checking = crate::update_notice::is_checking(app);
            let key = if checking {
                Key::CheckingUpdates
            } else {
                Key::CheckUpdates
            };
            MenuItem::with_id(
                app,
                MENU_CHECK_UPDATE,
                tray_i18n::label(lang, key),
                !checking,
                None::<&str>,
            )
            .context("build check update menu item")
        })
        .transpose()?;
    let sep1 = PredefinedMenuItem::separator(app).context("build separator")?;
    let sep2 = PredefinedMenuItem::separator(app).context("build separator")?;

    let mut items: Vec<&dyn tauri::menu::IsMenuItem<_>> = vec![
        &paste_stack,
        &preference,
        &toggle_listen,
        &sep1,
        &website,
        &open_source,
        &sep2,
    ];
    if let Some(download_update) = &download_update {
        items.push(download_update);
    }
    if let Some(check_update) = &check_update {
        items.push(check_update);
    }
    items.extend([
        &version_item as &dyn tauri::menu::IsMenuItem<_>,
        &relaunch,
        &exit,
    ]);

    MenuBuilder::new(app)
        .items(&items)
        .build()
        .context("build tray menu")
        .map_err(Into::into)
}

/// The language chosen in Preferences.
fn current_language(app: &AppHandle) -> Language {
    app.try_state::<crate::settings::SettingsStore>()
        .map(|s| s.snapshot().appearance.language)
        .unwrap_or_default()
}

/// The page of the website in the app's language; it exists in Italian and English.
fn website_url(lang: Language) -> &'static str {
    match lang {
        Language::ItIT => WEBSITE_URL_IT,
        Language::EnUS | Language::ZhCN => WEBSITE_URL,
    }
}

/// Opens a link of the menu in the default browser.
fn open_url(app: &AppHandle, url: &str) {
    if let Err(err) = app.opener().open_url(url, None::<&str>) {
        log::error!("tray open url failed: {err:?}");
    }
}

/// The mouse button that opens the panel: on Windows the left one shows the shelf.
const PANEL_BUTTON: MouseButton = if cfg!(target_os = "macos") {
    MouseButton::Left
} else {
    MouseButton::Right
};

/// Opens or closes the panel with its button; the press is noted first, because it hides an open
/// panel before the click completes.
fn handle_panel_click(app: &AppHandle, event: &TrayIconEvent) {
    let TrayIconEvent::Click {
        button,
        button_state,
        rect,
        ..
    } = event
    else {
        return;
    };
    if *button != PANEL_BUTTON {
        return;
    }
    if *button_state == MouseButtonState::Down {
        tray_panel::note_icon_press();
        return;
    }

    // Already physical px on both platforms: the scale is not used.
    let position: PhysicalPosition<f64> = rect.position.to_physical(1.0);
    let size: PhysicalSize<f64> = rect.size.to_physical(1.0);
    let icon = tray_panel::Rect {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = tray_panel::toggle(&app, icon) {
            log::error!("open tray panel failed: {err:?}");
            show_menu(&app);
        }
    });
}

/// The menu, for a panel that cannot open.
fn show_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    if let Err(err) = tray.with_inner_tray_icon(|inner| inner.show_menu()) {
        log::error!("open the tray menu failed: {err}");
    }
}

/// What the panel's buttons do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrayAction {
    Close,
    OpenShelf,
    OpenPreferences,
    CheckUpdate,
    InstallUpdate,
    Website,
    SourceCode,
    Relaunch,
    Quit,
}

/// Runs a panel button like the menu entry of the same name. The panel stays for the update ones:
/// it shows their result and progress.
pub fn run_panel_action(app: &AppHandle, action: TrayAction) -> Result<()> {
    if !matches!(action, TrayAction::CheckUpdate | TrayAction::InstallUpdate) {
        tray_panel::hide(app)?;
    }

    let id = match action {
        TrayAction::Close => return Ok(()),
        TrayAction::OpenShelf => return window::show_window(app, CLIPBOARD_WINDOW_LABEL),
        TrayAction::OpenPreferences => MENU_PREFERENCE,
        TrayAction::CheckUpdate => MENU_CHECK_UPDATE,
        TrayAction::InstallUpdate => MENU_INSTALL_UPDATE,
        TrayAction::Website => MENU_WEBSITE,
        TrayAction::SourceCode => MENU_OPEN_SOURCE,
        TrayAction::Relaunch => MENU_RELAUNCH,
        TrayAction::Quit => MENU_EXIT,
    };
    handle_menu_event(app, id);
    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        MENU_PASTE_STACK => {
            // Off the menu callback (main thread): the panel is set up on the main thread.
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = crate::paste_stack::toggle(&app) {
                    log::error!("tray toggle paste stack failed: {err:?}");
                }
            });
        }
        MENU_PREFERENCE => {
            if let Err(err) = window::show_window(app, PREFERENCE_WINDOW_LABEL) {
                log::error!("tray open preference failed: {err:?}");
            }
        }
        MENU_TOGGLE_LISTEN => {
            if pause::status(app).paused {
                pause::resume(app);
            } else {
                pause::pause(app, PauseLength::UntilResumed);
            }
        }
        MENU_WEBSITE => open_url(app, website_url(current_language(app))),
        MENU_OPEN_SOURCE => open_url(app, GITHUB_URL),
        MENU_INSTALL_UPDATE => crate::update_notice::install_from_tray(app),
        MENU_CHECK_UPDATE => crate::update_notice::check_from_tray(app),
        MENU_RELAUNCH => app.request_restart(),
        MENU_EXIT => {
            log::info!("quit chosen from the tray");
            app.exit(0);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_notice::AvailableUpdate;

    #[test]
    fn tooltip_names_the_update() {
        assert_eq!(tooltip(Language::EnUS, "1.2.2", None), "Plico v1.2.2");

        let update = AvailableUpdate {
            version: "1.2.3".into(),
            notes: String::new(),
            url: String::new(),
        };
        let text = tooltip(Language::ItIT, "1.2.2", Some(&update));
        assert!(text.contains("1.2.3"));
        assert!(!text.contains("{version}"));
    }
}
