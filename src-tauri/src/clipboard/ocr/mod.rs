//! Text recognition (OCR) in copied images, on the device: macOS Vision, Windows.Media.Ocr.
//!
//! Recognition never runs on the capture path. One low-priority worker thread (`clipboard-ocr`)
//! takes the newest image / one-image-file item not looked at yet (`ocr_status IS NULL`,
//! migration 0006), recognizes it and stores the text in `ocr_text` and in `search_text`, which
//! the FTS index already covers. The same queue backfills the images from before this feature,
//! newest first, and resumes after a restart; new copies wake the worker and go first.
//!
//! A row is claimed (`ocr_status = 'failed'`) before the engine sees it: if a native decoder
//! takes the whole app down, that image is not tried again on the next launch.
//!
//! Privacy: sensitive items are never recognized, recognized text that contains a key or token
//! is dropped, user files are only read when they are on a local disk, nothing leaves the
//! device.

mod source;
#[cfg(target_os = "macos")]
mod vision;
#[cfg(target_os = "macos")]
use vision as engine;
#[cfg(target_os = "windows")]
mod winrt;
#[cfg(target_os = "windows")]
use winrt as engine;

use std::panic::{self, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};

use super::ingest::files_search_text;
use super::secrets::contains_secret;
use crate::db::items::{self, OcrCandidate};
use crate::db::models::ClipboardKind;
use crate::db::DatabaseState;
use crate::settings::{Language, SettingsStore};

/// Text was recognized in an item; the payload is `{ id, availableActions }` so the shelf can
/// offer "copy text" on that card without reloading. Matches `TAURI_EVENT.CLIPBOARD_OCR_UPDATED`
/// in `src/constants/events.ts`.
pub const CLIPBOARD_OCR_UPDATED_EVENT: &str = "clipboard://ocr-updated";

/// Recognized text is cut to this many characters (a dense full-screen page is ~5 000).
const MAX_TEXT_CHARS: usize = 32_000;
/// Shortest rest between two items; the rest is at least as long as the last recognition, so
/// the worker is busy at most about half of the time while it backfills.
const MIN_PAUSE: Duration = Duration::from_millis(250);
/// Idle check when nothing wakes the worker (a missed wake-up is caught here).
const IDLE_WAIT: Duration = Duration::from_secs(10 * 60);
/// The backfill starts this long after launch, so it does not compete with startup; a copy
/// wakes the worker earlier.
const STARTUP_DELAY: Duration = Duration::from_secs(20);
/// Waits before trying an engine error again. Vision fails at once on the first requests while
/// macOS prepares its models (once per Mac, up to minutes), so an error is not final at once.
const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(30)];

/// Wakes the worker: a new copy was stored or the setting changed.
#[derive(Clone, Default)]
pub struct OcrQueue {
    signal: Arc<(Mutex<bool>, Condvar)>,
}

impl OcrQueue {
    fn notify(&self) {
        let (flag, condvar) = &*self.signal;
        *flag.lock().unwrap_or_else(PoisonError::into_inner) = true;
        condvar.notify_one();
    }

    /// Waits until woken or `timeout` passes, then clears the wake flag.
    fn wait(&self, timeout: Duration) {
        let (flag, condvar) = &*self.signal;
        let guard = flag.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = condvar
            .wait_timeout_while(guard, timeout, |woken| !*woken)
            .unwrap_or_else(PoisonError::into_inner);
        *guard = false;
    }
}

/// Wakes the OCR worker, if it runs. Cheap; called after every stored copy and settings change.
pub fn wake(app: &AppHandle) {
    if let Some(queue) = app.try_state::<OcrQueue>() {
        queue.notify();
    }
}

/// Starts the worker thread. Call once in setup, after the database and the image store.
pub fn init(app: &AppHandle) {
    let queue = OcrQueue::default();
    app.manage(queue.clone());

    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("clipboard-ocr".to_owned())
        .spawn(move || run(&app, &queue));
    if let Err(err) = spawned {
        log::error!("ocr: failed to start the worker: {err}");
    }
}

/// What recognition gave for one item.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Text(String),
    NoText,
    Skip(&'static str),
    Fail(String),
}

/// The engine cannot run at all on this machine (no Vision text recognition, no Windows OCR
/// language): the worker stops and the queue waits for a restart.
#[derive(Debug)]
pub(super) struct Unavailable(pub String);

fn run(app: &AppHandle, queue: &OcrQueue) {
    engine::prepare_worker_thread();
    queue.wait(STARTUP_DELAY);

    let mut current: Option<(Language, engine::Engine)> = None;
    loop {
        let Some(settings) = app.try_state::<SettingsStore>().map(|s| s.snapshot()) else {
            queue.wait(IDLE_WAIT);
            continue;
        };
        if !settings.clipboard.ocr.enabled {
            queue.wait(IDLE_WAIT);
            continue;
        }
        let Some(pool) = current_pool(app) else {
            queue.wait(IDLE_WAIT);
            continue;
        };
        let Some(candidate) = claim_next(&pool) else {
            queue.wait(IDLE_WAIT);
            continue;
        };

        let language = settings.appearance.language;
        if current.as_ref().is_none_or(|(lang, _)| *lang != language) {
            match engine::Engine::new(language) {
                Ok(engine) => current = Some((language, engine)),
                Err(Unavailable(reason)) => {
                    // The claimed row goes back to the queue for a later launch.
                    let _ = tauri::async_runtime::block_on(items::release_ocr_claim(
                        &pool,
                        &candidate.id,
                    ));
                    log::info!("ocr: text recognition unavailable, worker stopped: {reason}");
                    return;
                }
            }
        }
        let Some((_, engine)) = current.as_ref() else {
            continue;
        };

        let started = Instant::now();
        let outcome = recognize_candidate(app, engine, &candidate);
        let elapsed = started.elapsed();
        tauri::async_runtime::block_on(store(app, &pool, &candidate, outcome));
        log::debug!("ocr: item {} took {elapsed:?}", candidate.id);

        queue.wait(elapsed.max(MIN_PAUSE));
    }
}

fn current_pool(app: &AppHandle) -> Option<SqlitePool> {
    let db = app.try_state::<DatabaseState>()?;
    Some(tauri::async_runtime::block_on(db.pool()))
}

/// The newest waiting row, claimed for this worker; `None` when the queue is empty or the
/// database cannot be read (logged).
fn claim_next(pool: &SqlitePool) -> Option<OcrCandidate> {
    loop {
        let candidate = match tauri::async_runtime::block_on(items::next_ocr_candidate(pool)) {
            Ok(candidate) => candidate?,
            Err(err) => {
                log::warn!("ocr: read queue failed: {err}");
                return None;
            }
        };
        match tauri::async_runtime::block_on(items::claim_ocr(pool, &candidate.id)) {
            Ok(true) => return Some(candidate),
            // Deleted or handled since it was read: take the next one.
            Ok(false) => continue,
            Err(err) => {
                log::warn!("ocr: claim item failed: {err}");
                return None;
            }
        }
    }
}

/// Decides whether the item may be recognized, then runs the engine on its image, trying an
/// engine error again after a pause.
fn recognize_candidate(
    app: &AppHandle,
    engine: &engine::Engine,
    candidate: &OcrCandidate,
) -> Outcome {
    if candidate.is_sensitive {
        return Outcome::Skip("sensitive");
    }
    let png = match source::load_png(app, candidate) {
        Ok(png) => png,
        Err(reason) => return Outcome::Skip(reason),
    };

    let mut retries = RETRY_DELAYS.iter();
    loop {
        // A Rust panic only fails this item (native crashes are covered by the claim).
        let recognized = panic::catch_unwind(AssertUnwindSafe(|| engine.recognize(&png)));
        match recognized {
            Ok(Ok(text)) => return classify_text(&text),
            Ok(Err(err)) => match retries.next() {
                Some(delay) => {
                    log::debug!("ocr: item {} retried: {err:#}", candidate.id);
                    std::thread::sleep(*delay);
                }
                None => return Outcome::Fail(format!("{err:#}")),
            },
            Err(_) => return Outcome::Fail("engine panicked".to_owned()),
        }
    }
}

/// Cleans the engine's lines (trimmed, blank lines dropped, no spaces inside CJK text), cuts the
/// text and drops it when it holds a key or token.
fn classify_text(raw: &str) -> Outcome {
    let text = raw
        .lines()
        .map(|line| close_cjk_gaps(line.trim()))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
    if text.is_empty() {
        return Outcome::NoText;
    }
    if contains_secret(&text) {
        return Outcome::Skip("text contains a secret");
    }
    Outcome::Text(text)
}

/// Chinese / Japanese characters with no space between them, as typed: Windows OCR puts a space
/// between every character, which the trigram search would never match.
fn close_cjk_gaps(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    for (index, ch) in chars.iter().enumerate() {
        let between_cjk = *ch == ' '
            && index > 0
            && chars.get(index - 1).copied().is_some_and(is_cjk)
            && chars.get(index + 1).copied().is_some_and(is_cjk);
        if !between_cjk {
            out.push(*ch);
        }
    }
    out
}

/// Han, kana and CJK / fullwidth punctuation (not Hangul: Korean separates words with spaces).
fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3000}'..='\u{30ff}'
            | '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ffef}'
    )
}

/// `search_text` of an item after recognition: the text for an image; the file name and the text
/// for a files item.
fn search_text_with(candidate: &OcrCandidate, text: Option<&str>) -> Option<String> {
    match candidate.kind {
        ClipboardKind::Files => {
            let names = files_search_text(&candidate.content);
            Some(match text {
                Some(text) => format!("{names}\n{text}"),
                None => names,
            })
        }
        _ => text.map(str::to_owned),
    }
}

async fn store(app: &AppHandle, pool: &SqlitePool, candidate: &OcrCandidate, outcome: Outcome) {
    let id = candidate.id.as_str();
    let stored = match &outcome {
        Outcome::Text(text) => {
            let search_text = search_text_with(candidate, Some(text));
            items::store_ocr_text(pool, id, Some(text), search_text.as_deref()).await
        }
        Outcome::NoText => {
            let search_text = search_text_with(candidate, None);
            items::store_ocr_text(pool, id, None, search_text.as_deref()).await
        }
        Outcome::Skip(reason) => {
            log::debug!("ocr: item {id} skipped: {reason}");
            items::mark_ocr_skipped(pool, id).await
        }
        Outcome::Fail(reason) => {
            // The claim already left the row as failed.
            log::info!("ocr: item {id} failed: {reason}");
            Ok(())
        }
    };
    if let Err(err) = stored {
        log::warn!("ocr: store result for {id} failed: {err}");
        return;
    }

    if matches!(outcome, Outcome::Text(_)) {
        notify_card(app, pool, id).await;
    }
}

/// Sends the card's new actions to the shelf ("copy text" appears).
async fn notify_card(app: &AppHandle, pool: &SqlitePool, id: &str) {
    let item = match items::find_item_for_list_by_id(pool, id).await {
        Ok(Some(item)) => item,
        Ok(None) => return,
        Err(err) => {
            log::warn!("ocr: reload item {id} failed: {err}");
            return;
        }
    };
    let actions = super::view::available_actions(&item);
    if let Err(err) = app.emit(
        CLIPBOARD_OCR_UPDATED_EVENT,
        json!({ "id": id, "availableActions": actions }),
    ) {
        log::warn!("emit {CLIPBOARD_OCR_UPDATED_EVENT} failed: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(kind: ClipboardKind, content: &str) -> OcrCandidate {
        OcrCandidate {
            id: "id".to_owned(),
            kind,
            content: content.to_owned(),
            width: None,
            height: None,
            is_sensitive: false,
        }
    }

    #[test]
    fn classify_text_trims_lines_and_drops_blank_ones() {
        assert_eq!(
            classify_text("  Fattura 42 \n\n   Totale € 10  \n"),
            Outcome::Text("Fattura 42\nTotale € 10".to_owned())
        );
        assert_eq!(classify_text(" \n \n"), Outcome::NoText);
    }

    #[test]
    fn classify_text_closes_gaps_inside_cjk_text_only() {
        assert_eq!(
            classify_text("剪 贴 板 历 史 abc def"),
            Outcome::Text("剪贴板历史 abc def".to_owned())
        );
        assert_eq!(
            classify_text("안녕 하세요"),
            Outcome::Text("안녕 하세요".to_owned())
        );
    }

    #[test]
    fn classify_text_drops_text_with_a_secret() {
        let text = "token: ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghij";
        assert!(contains_secret(text), "fixture must look like a secret");
        assert!(matches!(classify_text(text), Outcome::Skip(_)));
    }

    #[test]
    fn classify_text_cuts_long_text() {
        let long = "a".repeat(MAX_TEXT_CHARS + 100);
        let Outcome::Text(text) = classify_text(&long) else {
            panic!("expected text");
        };
        assert_eq!(text.chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn search_text_keeps_file_names_of_files_items() {
        let files = candidate(ClipboardKind::Files, "/Users/me/Desktop/Shot.png");
        assert_eq!(
            search_text_with(&files, Some("Hello")).as_deref(),
            Some("Shot.png\nHello")
        );
        assert_eq!(search_text_with(&files, None).as_deref(), Some("Shot.png"));

        let image = candidate(ClipboardKind::Image, "abc.png");
        assert_eq!(
            search_text_with(&image, Some("Hello")).as_deref(),
            Some("Hello")
        );
        assert_eq!(search_text_with(&image, None), None);
    }

    #[test]
    fn queue_wait_returns_after_a_wake() {
        let queue = OcrQueue::default();
        let waker = queue.clone();
        let handle = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            waker.notify();
        });
        let started = Instant::now();
        queue.wait(Duration::from_secs(5));
        assert!(started.elapsed() < Duration::from_secs(5));
        handle.join().unwrap();
    }
}
