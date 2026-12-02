//! System tray, in Rust.
//!
//! - macOS: `assets/tray-mac.ico`, a Tauri resource, the black template glyph the menu bar
//!   tints. Windows: the colored glyph per taskbar theme and display scale, compiled in (see
//!   [`windows_icon`]).
//! - Menu text is translated and follows `Appearance.language` live (see [`crate::i18n::tray`]).
//! - Visibility follows `General.tray_icon`; after a language or visibility change
//!   `commands/settings.rs` calls [`apply`].

#[cfg(target_os = "windows")]
mod windows_icon;

use anyhow::Context;
use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "macos")]
use tauri::path::BaseDirectory;
use tauri::tray::TrayIconBuilder;
#[cfg(target_os = "windows")]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::clipboard::WatcherPause;
use crate::core::Result;
use crate::i18n::tray as tray_i18n;
use crate::i18n::tray::Key;
use crate::settings::{Language, Settings};
#[cfg(target_os = "windows")]
use crate::window::CLIPBOARD_WINDOW_LABEL;
use crate::window::{self, PREFERENCE_WINDOW_LABEL};

const TRAY_ID: &str = "app-tray";
const GITHUB_URL: &str = "https://github.com/Steve-Rog/Plico";

const MENU_PREFERENCE: &str = "tray::preference";
const MENU_PASTE_STACK: &str = "tray::paste_stack";
const MENU_TOGGLE_LISTEN: &str = "tray::toggle_listen";
const MENU_OPEN_SOURCE: &str = "tray::open_source";
const MENU_RELAUNCH: &str = "tray::relaunch";
const MENU_EXIT: &str = "tray::exit";
const MENU_INSTALL_UPDATE: &str = "tray::install_update";

pub fn init(app: &AppHandle, settings: &Settings) -> Result<()> {
    let lang = settings.appearance.language;
    let version = app.package_info().version.to_string();
    let paused = app
        .try_state::<WatcherPause>()
        .map(|s| s.is_paused())
        .unwrap_or(false);

    let icon = load_icon(app)?;
    let menu = build_menu(app, lang, &version, paused, false)?;

    let tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .tooltip(format!("Plico v{version}"))
        .menu(&menu)
        .on_menu_event(|app, event| handle_menu_event(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            // On macOS a left click already shows the menu (show_menu_on_left_click), not handled
            // here;
            // on Windows a left click shows the shelf.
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
            #[cfg(not(target_os = "windows"))]
            let _ = (tray, event);
        })
        .build(app)
        .context("build tray icon failed")?;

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
        .map(|s| s.is_paused())
        .unwrap_or(false);
    let menu = build_menu(
        app,
        settings.appearance.language,
        &version,
        paused,
        crate::paste_stack::is_active(app),
    )?;
    tray.set_menu(Some(menu)).context("tray set_menu failed")?;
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
    let lang = app
        .try_state::<crate::settings::SettingsStore>()
        .map(|s| s.snapshot().appearance.language)
        .unwrap_or_default();
    let version = app.package_info().version.to_string();
    let paused = app
        .try_state::<WatcherPause>()
        .map(|s| s.is_paused())
        .unwrap_or(false);
    let menu = build_menu(
        app,
        lang,
        &version,
        paused,
        crate::paste_stack::is_active(app),
    )?;
    tray.set_menu(Some(menu)).context("tray set_menu failed")?;
    Ok(())
}

/// Rebuilds the menu so its labels follow a state change made elsewhere (the Paste Stack).
pub fn refresh(app: &AppHandle) {
    if let Err(err) = rebuild_menu(app) {
        log::warn!("rebuild tray menu failed: {err}");
    }
}

#[cfg(target_os = "macos")]
fn load_icon(app: &AppHandle) -> Result<Image<'static>> {
    let relative = "assets/tray-mac.ico";
    let path = app
        .path()
        .resolve(relative, BaseDirectory::Resource)
        .with_context(|| format!("resolve tray icon resource {relative}"))?;
    Ok(Image::from_path(&path).with_context(|| format!("load tray icon from {path:?}"))?)
}

#[cfg(target_os = "windows")]
fn load_icon(_app: &AppHandle) -> Result<Image<'static>> {
    windows_icon::current_icon()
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
    let sep1 = PredefinedMenuItem::separator(app).context("build separator")?;
    let sep2 = PredefinedMenuItem::separator(app).context("build separator")?;

    let mut items: Vec<&dyn tauri::menu::IsMenuItem<_>> = vec![
        &paste_stack,
        &preference,
        &toggle_listen,
        &sep1,
        &open_source,
        &sep2,
    ];
    if let Some(download_update) = &download_update {
        items.push(download_update);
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
            if let Some(pause) = app.try_state::<WatcherPause>() {
                let next = !pause.is_paused();
                pause.set_paused(next);
                log::info!("clipboard watcher paused = {next}");
                if let Err(err) = rebuild_menu(app) {
                    log::warn!("rebuild tray menu after toggle failed: {err}");
                }
            }
        }
        MENU_OPEN_SOURCE => {
            if let Err(err) = app.opener().open_url(GITHUB_URL, None::<&str>) {
                log::error!("tray open url failed: {err:?}");
            }
        }
        MENU_INSTALL_UPDATE => crate::update_notice::install_from_tray(app),
        MENU_RELAUNCH => app.restart(),
        MENU_EXIT => {
            log::info!("quit chosen from the tray menu");
            app.exit(0);
        }
        _ => {}
    }
}
