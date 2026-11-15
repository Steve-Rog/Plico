//! Paste Stack: collect items, then paste them one after another into the frontmost app.
//!
//! The stack is a queue of history item ids, in memory only (it ends with the app). While it is
//! active, every copy the watcher stores joins it, the shelf can add items, and the paste-next
//! global shortcut (registered only while it is active, see `shortcut::apply`) pastes the front
//! item through the same path as Enter in the shelf, then drops it. The system ⌘V / Ctrl+V is
//! never intercepted.

mod state;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::clipboard::{ImageStore, WritebackGuard};
use crate::core::Result;
use crate::db::items::{find_item_by_id, find_items_for_list_by_ids};
use crate::db::models::ClipboardItem;
use crate::db::DatabaseState;
use crate::settings::SettingsStore;
use crate::window;

use state::PasteStack;
pub use state::{PasteStackStatus, MAX_STACK_ITEMS};

/// Sent on every change of the stack, payload [`PasteStackStatus`].
pub const PASTE_STACK_UPDATED_EVENT: &str = "paste-stack://updated";

/// Longest item id accepted from the frontend (ids are UUIDs).
const MAX_ID_LEN: usize = 64;

/// How long a paste waits for the shortcut's modifier keys to go up before giving up. Long, so
/// holding ⌥⇧ while tapping N a few times queues the pastes instead of dropping them.
const MODIFIER_RELEASE_TIMEOUT: Duration = Duration::from_secs(10);

/// The stack plus a lock that makes paste-next presses run one after another, in order.
#[derive(Default)]
pub struct PasteStackState {
    stack: Mutex<PasteStack>,
    paste_turn: tokio::sync::Mutex<()>,
}

/// The stack with its items loaded for the panel, in paste order.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteStackView {
    pub active: bool,
    pub items: Vec<ClipboardItem>,
}

pub fn init(app: &AppHandle) {
    app.manage(PasteStackState::default());
}

/// Runs `f` on the stack; `None` before setup managed it.
fn with_stack<R>(app: &AppHandle, f: impl FnOnce(&mut PasteStack) -> R) -> Option<R> {
    let state = app.try_state::<PasteStackState>()?;
    let mut stack = state.stack.lock().unwrap_or_else(|poisoned| {
        log::error!("paste stack mutex poisoned, recovering");
        poisoned.into_inner()
    });

    Some(f(&mut stack))
}

pub fn is_active(app: &AppHandle) -> bool {
    with_stack(app, |stack| stack.is_active()).unwrap_or(false)
}

pub fn status(app: &AppHandle) -> PasteStackStatus {
    with_stack(app, |stack| stack.status()).unwrap_or(PasteStackStatus {
        active: false,
        count: 0,
    })
}

/// Starts a stack when none runs, ends the running one otherwise.
pub fn toggle(app: &AppHandle) -> Result<()> {
    if is_active(app) {
        stop(app)
    } else {
        start(app)
    }
}

/// Starts a stack (a running one keeps its items) and shows the panel.
pub fn start(app: &AppHandle) -> Result<()> {
    let was_active = with_stack(app, |stack| {
        let was_active = stack.is_active();
        stack.start();
        was_active
    })
    .unwrap_or(true);

    if !was_active {
        log::info!("paste stack started");
        on_active_changed(app);
    }

    // The shelf button follows the stack even if the panel fails to show.
    notify(app);

    window::paste_stack::show(app)
}

/// Ends the stack, forgets its items and closes the panel.
pub fn stop(app: &AppHandle) -> Result<()> {
    let was_active = with_stack(app, |stack| {
        let was_active = stack.is_active();
        stack.stop();
        was_active
    })
    .unwrap_or(false);

    if was_active {
        log::info!("paste stack ended");
        on_active_changed(app);
    }

    let hidden = window::paste_stack::hide(app);
    notify(app);

    hidden
}

/// Adds history items in the order given, starting a stack when none runs. Ids that name no
/// history item are dropped.
pub async fn add(app: &AppHandle, ids: &[String]) -> Result<usize> {
    let pool = app.state::<DatabaseState>().pool().await;
    let wanted: Vec<String> = ids
        .iter()
        .filter(|id| !id.trim().is_empty() && id.len() <= MAX_ID_LEN)
        .cloned()
        .collect();
    let found = find_items_for_list_by_ids(&pool, &wanted).await?;
    let existing: Vec<String> = wanted
        .into_iter()
        .filter(|id| found.iter().any(|item| &item.id == id))
        .collect();

    if !is_active(app) {
        start(app)?;
    }

    let added = with_stack(app, |stack| stack.extend(existing)).unwrap_or(0);
    notify(app);

    Ok(added)
}

/// A copy the watcher just stored: it joins a running stack (not the writeback of the item just
/// pasted from it).
pub fn on_captured(app: &AppHandle, id: &str) {
    if with_stack(app, |stack| stack.capture(id, Instant::now())).unwrap_or(false) {
        notify(app);
    }
}

pub fn remove(app: &AppHandle, id: &str) {
    if with_stack(app, |stack| stack.remove(id)).unwrap_or(false) {
        notify(app);
    }
}

pub fn reverse(app: &AppHandle) {
    with_stack(app, PasteStack::reverse);
    notify(app);
}

pub fn clear(app: &AppHandle) {
    with_stack(app, PasteStack::clear);
    notify(app);
}

/// The stack with its items decorated like shelf cards (masking, thumbnails, app icons). They
/// are read like list items, so a text item's full content never reaches the panel webview. Ids
/// whose item was deleted from the history meanwhile are dropped from the stack too.
pub async fn view(app: &AppHandle) -> Result<PasteStackView> {
    let (active, ids) =
        with_stack(app, |stack| (stack.is_active(), stack.ids())).unwrap_or((false, Vec::new()));

    let pool = app.state::<DatabaseState>().pool().await;
    let mut found = find_items_for_list_by_ids(&pool, &ids).await?;
    let mut items = Vec::with_capacity(ids.len());
    let mut missing = Vec::new();
    for id in ids {
        match found.iter().position(|item| item.id == id) {
            Some(index) => items.push(found.swap_remove(index)),
            None => missing.push(id),
        }
    }

    // Only the ids found missing: items added while this read ran stay.
    if !missing.is_empty() {
        with_stack(app, |stack| stack.retain(|id| !missing.contains(id)));
        notify(app);
    }

    let settings = app.state::<SettingsStore>().snapshot();
    let image_store = app.state::<ImageStore>();
    let app_icon_store = app.state::<crate::clipboard::AppIconStore>();
    let file_icon_store = app.state::<crate::clipboard::FileIconStore>();
    let view = crate::clipboard::view::ListView::new(
        app,
        &pool,
        &image_store,
        &app_icon_store,
        &file_icon_store,
        &settings,
    );
    for item in &mut items {
        view.decorate(item).await?;
    }

    Ok(PasteStackView { active, items })
}

/// Pastes the front item into the frontmost app and drops it; the stack ends after its last
/// item. Presses wait for each other, so a burst of presses pastes in order. Items deleted from
/// the history are skipped. A failed paste puts the item back in front.
pub async fn paste_next(app: &AppHandle) -> Result<()> {
    let state = app.state::<PasteStackState>();
    let _turn = state.paste_turn.lock().await;

    if !has_items(app) {
        return Ok(());
    }

    // The shelf's paste would only bring the editor back; keep the item for later.
    if window::text_editor::is_open() {
        return window::text_editor::focus(app);
    }

    if !crate::keystroke::wait_modifiers_released(MODIFIER_RELEASE_TIMEOUT).await {
        log::info!("paste stack: shortcut keys still held, paste skipped");
        return Ok(());
    }

    let pool = app.state::<DatabaseState>().pool().await;
    let store = app.state::<ImageStore>();
    let guard = app.state::<Arc<WritebackGuard>>();

    while let Some(id) = with_stack(app, PasteStack::pop_front).flatten() {
        match find_item_by_id(&pool, &id).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                log::info!("paste stack: item {id} no longer in the history, skipped");
                continue;
            }
            Err(err) => {
                with_stack(app, |stack| stack.push_front(id));
                notify(app);
                return Err(err);
            }
        }

        with_stack(app, |stack| stack.mark_pasted(&id, Instant::now()));

        if let Err(err) = crate::clipboard::paste::paste_item(
            app,
            &pool,
            store.inner(),
            guard.inner(),
            &id,
            false,
        )
        .await
        {
            with_stack(app, |stack| stack.push_front(id));
            notify(app);
            return Err(err);
        }

        // Let the target app read this item before a queued press writes the next one.
        tokio::time::sleep(crate::clipboard::paste::MULTI_PASTE_GAP).await;
        break;
    }

    if has_items(app) {
        notify(app);
        return Ok(());
    }

    stop(app)
}

fn has_items(app: &AppHandle) -> bool {
    with_stack(app, |stack| stack.is_active() && !stack.is_empty()).unwrap_or(false)
}

/// The paste-next shortcut exists only while a stack runs, and the tray item names the state.
fn on_active_changed(app: &AppHandle) {
    let settings = app.state::<SettingsStore>().snapshot();
    if let Err(err) = crate::shortcut::apply(app, &settings.shortcuts) {
        log::warn!("paste stack: register shortcuts failed: {err}");
    }

    crate::tray::refresh(app);
}

fn notify(app: &AppHandle) {
    if let Err(err) = app.emit(PASTE_STACK_UPDATED_EVENT, status(app)) {
        log::warn!("emit {PASTE_STACK_UPDATED_EVENT} failed: {err}");
    }
}
