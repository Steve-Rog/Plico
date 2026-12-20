//! A staged shelf may enter only after its current opening view has been painted.

use std::sync::Mutex;
use std::time::Duration;

use tauri::AppHandle;
use tokio::sync::oneshot;

use crate::core::sync::LockExt;
use crate::core::Result;

type StartSlide = Box<dyn FnOnce(&AppHandle) + Send>;

#[derive(Default)]
struct Opening {
    generation: u64,
    pending: Option<StartSlide>,
}

impl Opening {
    fn prepare(&mut self, start: StartSlide) -> u64 {
        self.generation += 1;
        self.pending = Some(start);
        self.generation
    }

    fn take(&mut self, generation: u64) -> Option<StartSlide> {
        if self.generation != generation {
            return None;
        }

        self.pending.take()
    }
}

static OPENING: Mutex<Opening> = Mutex::new(Opening {
    generation: 0,
    pending: None,
});

/// Lets a cold page recover an opening requested before its listener was installed.
pub fn pending() -> Option<u64> {
    let opening = OPENING.lock_or_recover();
    opening.pending.as_ref().map(|_| opening.generation)
}

/// Requests the final opening view while the native window is out of sight.
pub(super) fn prepare(app: &AppHandle, start: impl FnOnce(&AppHandle) + Send + 'static) {
    let generation = OPENING.lock_or_recover().prepare(Box::new(start));
    super::shelf_shown(app, Some(generation));

    // A renderer that failed to start must release the parked window and its focus. A timeout
    // cancels the opening so it cannot reveal an incomplete view.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if OPENING.lock_or_recover().take(generation).is_some() {
                log::warn!("shelf opening view did not become ready");
                if let Err(err) = super::hide_window(&handle, super::CLIPBOARD_WINDOW_LABEL) {
                    log::warn!("cancel shelf opening failed: {err}");
                }
            }
        });
    });
}

pub(super) fn cancel() {
    OPENING.lock_or_recover().pending = None;
}

/// Acknowledges the view after its slide has started on the main thread. A hide or a new show
/// can invalidate this view while it is queued.
pub async fn view_ready(app: &AppHandle, generation: u64) -> Result<bool> {
    let handle = app.clone();
    let (started, result) = oneshot::channel();
    app.run_on_main_thread(move || {
        let start = OPENING.lock_or_recover().take(generation);
        let accepted = start.is_some();
        if let Some(start) = start {
            start(&handle);
        }
        let _ = started.send(accepted);
    })
    .map_err(|err| anyhow::anyhow!(err))?;

    result.await.map_err(|err| anyhow::anyhow!(err).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readiness_only_releases_its_own_opening_once() {
        let mut opening = Opening::default();
        let old = opening.prepare(Box::new(|_| {}));
        let current = opening.prepare(Box::new(|_| {}));

        assert!(opening.take(old).is_none());
        assert!(opening.take(current).is_some());
        assert!(opening.take(current).is_none());
    }
}
