mod admin;
mod autostart;
mod backup;
mod clipboard;
mod commands;
mod core;
mod db;
mod drag_out;
mod i18n;
#[cfg(target_os = "windows")]
mod keyboard;
mod keystroke;
mod lan;
mod menu;
#[cfg(target_os = "windows")]
mod mouse;
mod paste_stack;
mod settings;
mod shortcut;
mod storage;
mod tray;
mod update_notice;
mod window;

use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First, before any thread, plugin or WebView2: an elevated process must not keep the
    // user-writable environment (WebView2 overrides, user PATH) it was started with.
    admin::harden_elevated_process();
    admin::handle_startup_auto_elevation();

    // The Webview log target sends logs to the frontend devtools console, dev only;
    // production writes only to the LogDir file; Stdout only in debug (a Windows release stdout
    // buffer can block, and the user's webview console must not get logs).
    let mut log_targets = vec![tauri_plugin_log::Target::new(
        tauri_plugin_log::TargetKind::LogDir { file_name: None },
    )];
    if cfg!(debug_assertions) {
        log_targets.push(tauri_plugin_log::Target::new(
            tauri_plugin_log::TargetKind::Stdout,
        ));
        log_targets.push(tauri_plugin_log::Target::new(
            tauri_plugin_log::TargetKind::Webview,
        ));
    }

    let log_plugin = tauri_plugin_log::Builder::new()
        .level(if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        })
        // The SVG thumbnailer's crates warn with values from the user's files; never logged.
        .level_for("usvg", log::LevelFilter::Off)
        .level_for("resvg", log::LevelFilter::Off)
        .level_for("simplecss", log::LevelFilter::Off)
        .level_for("tiny_skia", log::LevelFilter::Off)
        .targets(log_targets)
        .build();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(
            |app_handle, argv, _cwd| {
                // A click on the Windows update notification starts Plico with a plico:// link.
                // Checked first: other arguments of such a launch are ignored.
                if update_notice::handle_link_args(app_handle, &argv) {
                    return;
                }

                if let Some(path) = backup::backup_path_from_args(&argv) {
                    if let Err(err) = backup::emit_received_backup(
                        app_handle,
                        path,
                        backup::BackupReceiveSource::OpenFile,
                    ) {
                        log::error!("receive backup from second instance failed: {err:?}");
                    }
                    return;
                }

                // Several old login items may start instances at the same time. A second instance
                // only exits;
                // it must not count as a manual reopen, or Preferences would show up unexpectedly.
                if autostart::is_autostart_launch(&argv) {
                    return;
                }

                if let Err(err) = show_default_foreground_window(app_handle) {
                    log::error!("show foreground window on second instance failed: {err:?}");
                }
            },
        ))
        .plugin(log_plugin)
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_plugin_macos_permissions::init());

    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(core::prevent_default::init())
        .invoke_handler(tauri::generate_handler![
            commands::lan_status,
            commands::lan_set_enabled,
            commands::lan_set_allow_sensitive,
            commands::lan_list_peers,
            commands::lan_set_receive,
            commands::lan_set_auto_send,
            commands::lan_remove_peer,
            commands::lan_reset_trust,
            commands::lan_allow_firewall,
            commands::lan_send_item,
            commands::lan_pair_open,
            commands::lan_pair_cancel,
            commands::lan_pair_state,
            commands::lan_pair_with,
            commands::lan_pair_accept,
            commands::lan_pair_confirm,
            #[cfg(target_os = "macos")]
            commands::lan_open_local_network_settings,
            commands::lan_restart,
            commands::get_run_as_admin_status,
            commands::set_run_as_admin,
            commands::restart_as_admin,
            commands::remove_stale_admin_tasks,
            commands::list_clipboard_items,
            commands::locate_clipboard_history_item,
            commands::list_clipboard_item_ids,
            commands::ensure_image_thumbnail,
            commands::open_external_url,
            commands::list_clipboard_groups,
            commands::create_clipboard_group,
            commands::update_clipboard_group,
            commands::update_clipboard_groups_layout,
            commands::delete_clipboard_group,
            commands::import_clipboard_group_svg,
            commands::list_automatic_pinboard_rules,
            commands::create_automatic_pinboard_rule,
            commands::update_automatic_pinboard_rule,
            commands::delete_automatic_pinboard_rule,
            commands::list_all_apps,
            commands::list_history_apps,
            commands::add_clipboard_app_from_path,
            commands::delete_unreferenced_clipboard_apps,
            commands::get_clipboard_preview_payload,
            commands::play_copy_sound,
            commands::save_clipboard_image_to_file,
            commands::write_to_clipboard,
            commands::copy_clipboard_item_text,
            commands::paste_clipboard_item,
            commands::paste_clipboard_item_qr,
            commands::paste_clipboard_items_as,
            commands::paste_clipboard_items,
            commands::haptic_tick,
            commands::get_paste_stack,
            commands::get_paste_stack_status,
            commands::toggle_paste_stack,
            commands::close_paste_stack,
            commands::add_to_paste_stack,
            commands::remove_from_paste_stack,
            commands::reverse_paste_stack,
            commands::clear_paste_stack,
            commands::start_drag_clipboard_item,
            commands::toggle_clipboard_item_favorite,
            commands::toggle_clipboard_item_pinned,
            commands::delete_clipboard_item,
            commands::restore_deleted_clipboard_item,
            commands::clear_clipboard_items,
            commands::update_clipboard_item_note,
            commands::update_clipboard_item_text,
            commands::get_clipboard_item_text,
            commands::get_link_qr_svg,
            commands::preview_clipboard_item_as,
            commands::read_sensitive_clipboard_item,
            commands::open_text_editor,
            commands::edit_clipboard_image,
            commands::close_text_editor,
            commands::get_text_editor_session,
            commands::toggle_clipboard_item_group,
            commands::open_clipboard_item_link,
            commands::open_ticket,
            commands::reveal_clipboard_item,
            commands::show_window,
            commands::hide_window,
            commands::show_context_submenu,
            commands::hide_context_submenu,
            commands::hide_context_menus,
            commands::get_context_menu_payload,
            commands::get_context_submenu_payload,
            commands::notify_window_ready,
            commands::get_pending_shelf_open,
            commands::notify_shelf_view_ready,
            commands::set_window_dirty,
            commands::acquire_window_keepalive,
            commands::release_window_keepalive,
            commands::get_window_lifecycle_snapshot,
            commands::open_preference_with_highlight,
            commands::take_pending_preference_highlight,
            commands::open_onboarding,
            commands::set_onboarding_step,
            commands::finish_onboarding,
            commands::detect_legacy_data,
            commands::import_legacy_data,
            commands::show_taskbar_icon,
            commands::set_clipboard_search_typing,
            commands::set_clipboard_window_pinned,
            commands::set_clipboard_window_auto_hide_suspended,
            commands::set_clipboard_window_editing,
            commands::show_clipboard_preview,
            commands::close_clipboard_preview,
            commands::get_clipboard_preview_state,
            commands::get_settings,
            commands::suspend_global_shortcuts,
            commands::resume_global_shortcuts,
            commands::update_settings,
            commands::reset_settings,
            commands::system_language_needs_restart,
            commands::restart_app,
            commands::export_history_backup,
            commands::inspect_history_backup,
            commands::take_pending_backup,
            commands::import_history_backup,
            commands::get_storage_usage,
            commands::get_storage_location,
            commands::change_storage_location,
            commands::reset_storage_location,
            commands::clean_resource_cache,
            commands::open_preference_directory,
            commands::set_autostart,
            commands::check_for_update,
            commands::get_available_update,
            commands::open_available_update,
            commands::install_available_update,
            commands::get_update_progress,
            commands::get_capture_pause,
            commands::set_capture_pause,
            commands::set_tray_panel_height,
            commands::run_tray_action,
            menu::clipboard_item::popup_clipboard_item_menu,
            menu::clipboard_item::list_clipboard_item_formats,
        ])
        .on_menu_event(|app, event| {
            #[cfg(target_os = "macos")]
            if menu::app_menu::handle_event(app, event.id().as_ref()) {
                return;
            }

            menu::clipboard_item::handle_menu_event(app, event.id().as_ref());
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            core::panic_log::install();
            i18n::init(&handle);
            clipboard::transform::highlight::warm_up();

            // macOS: the plugin must be registered before to_panel.
            #[cfg(target_os = "macos")]
            window::macos::register_plugin(&handle);

            // Must run before anything resolves the data dir: those calls create it, and an
            // existing data dir means "already migrated".
            if let Err(err) =
                tauri::async_runtime::block_on(core::legacy_migration::migrate_legacy_data(&handle))
            {
                log::error!("legacy data migration failed: {err:?}");
                core::legacy_migration::report_failure_and_exit(&handle, &err);
                return Ok(());
            }

            let window_state_store = window::WindowStateStore::new(&handle).map_err(|err| {
                log::error!("window state store initialization failed: {err:?}");
                err
            })?;
            handle.manage(window_state_store);

            handle.manage(window::lifecycle::WindowLifecycleManager::new());

            let settings = settings::init(&handle).map_err(|err| {
                log::error!("settings initialization failed: {err:?}");
                err
            })?;

            let pool = match tauri::async_runtime::block_on(db::init(&handle)) {
                Ok(pool) => pool,
                Err(err) => {
                    log::error!("database initialization failed: {err:?}");
                    report_database_failure_and_exit(&handle, &err);
                    return Ok(());
                }
            };

            // Before the first list query and the startup sweep ask which files have thumbnails.
            tauri::async_runtime::spawn_blocking(clipboard::file_thumbnail::warm_up);

            let handle_db = handle.clone();
            tauri::async_runtime::block_on(async move {
                seed_default_pinboard(&handle_db, &pool).await;
                let database = db::DatabaseState::new(pool);
                handle_db.manage(database.clone());
                lan::init(&handle_db, database);
                clipboard::image_edit::init(&handle_db);
                clipboard::init(&handle_db)?;
                core::paths::allow_asset_scope(&handle_db)?;
                Ok::<_, anyhow::Error>(())
            })?;

            paste_stack::init(&handle);

            shortcut::init(&handle, &settings.shortcuts).map_err(|err| {
                log::error!("global shortcut initialization failed: {err:?}");
                err
            })?;

            autostart::init(&handle).map_err(|err| {
                log::error!("autostart initialization failed: {err:?}");
                err
            })?;
            if let Err(err) = autostart::sync_enabled(&handle, settings.general.auto_start) {
                log::warn!("autostart setting sync failed: {err}");
            }
            update_notice::init(&handle);

            // Off the main thread: up to four schtasks runs. Not elevated, Plico cannot delete
            // the tasks it should not keep: a notification leads to the elevated delete.
            let run_as_admin = settings.general.run_as_admin;
            let admin_app = handle.clone();
            std::thread::spawn(move || {
                admin::sync_scheduled_task(run_as_admin);
                // A debug build is never protected, so it would offer to delete the tasks of the
                // installed Plico; Preferences still shows them for QA.
                #[cfg(target_os = "windows")]
                if !cfg!(debug_assertions) && admin::has_stale_scheduled_tasks(run_as_admin) {
                    update_notice::notify_stale_admin_tasks(&admin_app);
                }
                #[cfg(not(target_os = "windows"))]
                let _ = admin_app;
            });

            if let Err(err) = tray::init(&handle, &settings) {
                log::error!("tray initialization failed: {err:?}");
            }

            #[cfg(target_os = "macos")]
            if let Err(err) = menu::app_menu::apply(&handle, settings.appearance.language) {
                log::error!("app menu initialization failed: {err:?}");
            }

            // Platform shelf window setup: an NSPanel on macOS
            #[cfg(target_os = "macos")]
            if let Err(err) = window::macos::setup_clipboard_panel(&handle) {
                log::error!("setup clipboard NSPanel failed: {err:?}");
            }

            menu::clipboard_item::init(&handle);

            #[cfg(target_os = "windows")]
            menu::context_window::init(&handle);

            if !settings.onboarding.completed {
                if let Err(err) = window::open_onboarding(&handle) {
                    log::error!("open onboarding window failed: {err:?}");
                }
            }

            window::reopen_preferences_if_marked(&handle);

            // Windows cold start by file association: the first instance takes the backup path
            // from its own arguments.
            // A double click while running goes through the `single_instance` callback; this
            // covers a double click while not running,
            // where the path would be lost (the app starts but Preferences does not open). macOS
            // uses `RunEvent::Opened` instead.
            // The same for a click on an update notification shown before Plico quit; other
            // arguments of such a launch are ignored.
            #[cfg(target_os = "windows")]
            {
                let launch_args = std::env::args().collect::<Vec<_>>();
                let from_notification = update_notice::handle_launch_link(&handle, &launch_args);
                let backup_path =
                    backup::backup_path_from_args(&launch_args).filter(|_| !from_notification);
                if let Some(path) = backup_path {
                    if let Err(err) = backup::emit_received_backup(
                        &handle,
                        path,
                        backup::BackupReceiveSource::OpenFile,
                    ) {
                        log::error!("receive backup from launch args failed: {err:?}");
                    }
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(target_os = "macos")]
            if window.label() == crate::window::PREFERENCE_WINDOW_LABEL
                && matches!(event, WindowEvent::Focused(true))
            {
                lan::preferences_focused(window.app_handle());
            }

            #[cfg(target_os = "windows")]
            if window.label() == window::tray_panel::TRAY_PANEL_WINDOW_LABEL
                && matches!(event, WindowEvent::Focused(false))
            {
                if let Err(err) = window::tray_panel::hide(window.app_handle()) {
                    log::warn!("hide tray panel on blur failed: {err}");
                }
            }

            if let WindowEvent::CloseRequested { api, .. } = event {
                if window::intercept_close_request(window) {
                    api.prevent_close();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app_handle, event| {
            // macOS cold start by file association: `RunEvent::Ready` usually comes before the
            // `Opened` the system sends,
            // but the order is not guaranteed. Both go through the backup module's readiness
            // gate, so no window is created before ready.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Ready = &event {
                backup::mark_app_ready(app_handle);
            }

            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen {
                has_visible_windows,
                ..
            } = event
            {
                window::handle_reopen(app_handle, has_visible_windows);
            }

            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &event {
                // The whole handler is wrapped in catch_unwind: tao calls this callback from ObjC
                // `application:openURLs:`
                // synchronously across an `extern "C"` boundary, where a panic cannot unwind
                // (`panic_cannot_unwind`)
                // and aborts. The readiness gate removes the main panic source; this still keeps
                // the process alive.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    for url in urls {
                        if url.scheme() != "file" {
                            continue;
                        }
                        let Ok(path) = url.to_file_path() else {
                            continue;
                        };
                        if !backup::is_backup_path(&path) {
                            continue;
                        }
                        backup::handle_open_file(
                            app_handle,
                            path,
                            backup::BackupReceiveSource::OpenFile,
                        );
                        break;
                    }
                }));

                if result.is_err() {
                    log::error!("panic while handling Opened event (caught at C boundary)");
                }
            }

            // The exit steps are logged so a quit that never completes shows where it stopped.
            // Save every window's geometry before exiting (covers "resized, then quit without
            // closing the window"). Not after a startup failure (no database): the windows were
            // never placed, so saving would overwrite the user's shelf geometry with defaults.
            if let tauri::RunEvent::ExitRequested { code, .. } = &event {
                log::info!("exit requested (code {code:?})");
                if app_handle.try_state::<db::DatabaseState>().is_some() {
                    window::save_all_window_states(app_handle);
                }
            }

            // The app is really exiting (also ⌘Q / Quit from the app menu, which skip
            // `ExitRequested`): commit the deletions still in the undo window (image files).
            if let tauri::RunEvent::Exit = event {
                log::info!("exiting: committing pending deletions");
                tauri::async_runtime::block_on(async {
                    lan::stop(app_handle).await;
                    clipboard::image_edit::stop(app_handle).await;
                    clipboard::finalize_pending(app_handle).await;
                });
                log::info!("exit cleanup done");
            }
        });
}

fn show_default_foreground_window(app_handle: &tauri::AppHandle) -> core::Result<()> {
    if let Some(settings_store) = app_handle.try_state::<settings::SettingsStore>() {
        if !settings_store.snapshot().onboarding.completed {
            return window::open_onboarding(app_handle);
        }
    }

    window::show_window(app_handle, window::PREFERENCE_WINDOW_LABEL)
}

/// Tells the user the history database cannot be opened (a failed migration, a damaged or locked
/// file), where the data is, and the technical cause; Plico quits once the message is closed.
fn report_database_failure_and_exit(app: &tauri::AppHandle, err: &core::AppError) {
    let label = i18n::text(i18n::commands::Key::DatabaseOpenFailed);
    let message = match core::paths::db_dir(app) {
        Ok(folder) => format!("{label}\n\n{}\n\n{err:#}", folder.display()),
        Err(_) => format!("{label}\n\n{err:#}"),
    };

    core::startup_error::report_and_exit(app, message);
}

/// Creates the starter pinboard once, so a new history shows that pinboards exist. The settings
/// flag keeps it from coming back after the user deletes it. Failures are logged, not fatal.
async fn seed_default_pinboard(app: &tauri::AppHandle, pool: &sqlx::SqlitePool) {
    let Some(store) = app.try_state::<settings::SettingsStore>() else {
        return;
    };
    let current = store.snapshot();
    if current.onboarding.default_pinboard_created {
        return;
    }

    let name = i18n::default_pinboard_name(current.appearance.language);
    if let Err(err) = db::groups::insert_default_pinboard_if_none(pool, name).await {
        log::warn!("creating the starter pinboard failed: {err:?}");
        return;
    }

    let patch = serde_json::json!({ "onboarding": { "defaultPinboardCreated": true } });
    if let Err(err) = store.update(patch) {
        log::warn!("saving the starter pinboard flag failed: {err:?}");
    }
}
