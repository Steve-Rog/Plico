//! Paste Stack: collect items, then paste them one after another into the frontmost app.
//!
//! The stack is a queue of history item ids, in memory only (it ends with the app). While it is
//! active, every copy the watcher stores joins it, the shelf can add items, and the paste-next
//! global shortcut (registered only while it is active, see `shortcut::apply`) pastes the front
//! item through the same path as Enter in the shelf, then drops it. The system ⌘V / Ctrl+V is
//! never intercepted.

mod state;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::clipboard::{ImageStore, WritebackGuard};
use crate::core::Result;
use crate::db::items::find_item_by_id;
use crate::db::models::ClipboardItem;
use crate::db::DatabaseState;
use crate::settings::SettingsStore;
use crate::window;

use state::PasteStack;
pub use state::{PasteStackStatus, MAX_STACK_ITEMS};

/// Sent on every change of the stack, payload [`PasteStackStatus`].
pub const PASTE_STACK_UPDATED_EVENT: &str = "paste-stack://updated";

/// How long a paste waits for the shortcut's modifier keys to go up before giving up.
const MODIFIER_RELEASE_TIMEOUT: Duration = Duration::from_millis(1500);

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

    window::paste_stack::show(app)?;
    notify(app);

    Ok(())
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

/// Adds items in the order given, starting a stack when none runs.
pub fn add(app: &AppHandle, ids: &[String]) -> Result<usize> {
    if !is_active(app) {
        start(app)?;
    }

    let added = with_stack(app, |stack| stack.extend(ids.iter().cloned())).unwrap_or(0);
    notify(app);

    Ok(added)
}

/// A copy the watcher just stored: it joins a running stack.
pub fn on_captured(app: &AppHandle, id: &str) {
    let added = with_stack(app, |stack| {
        if !stack.is_active() {
            return 0;
        }

        stack.extend([id])
    })
    .unwrap_or(0);

    if added > 0 {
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

/// The stack with its items decorated like shelf cards (masking, thumbnails, app icons). Ids
/// whose item was deleted from the history meanwhile are dropped from the stack too.
pub async fn view(app: &AppHandle) -> Result<PasteStackView> {
    let (active, ids) =
        with_stack(app, |stack| (stack.is_active(), stack.ids())).unwrap_or((false, Vec::new()));

    let pool = app.state::<DatabaseState>().pool().await;
    let mut items = Vec::with_capacity(ids.len());
    for id in &ids {
        if let Some(item) = find_item_by_id(&pool, id).await? {
            items.push(item);
        }
    }

    if items.len() < ids.len() {
        let kept: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        with_stack(app, |stack| stack.retain(|id| kept.contains(id)));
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
        if find_item_by_id(&pool, &id).await?.is_none() {
            log::info!("paste stack: item {id} no longer in the history, skipped");
            continue;
        }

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
