pub(crate) mod app_identity;
mod app_store;
mod apps_registry;
mod blob;
mod capture_boundary;
pub(crate) mod card_text;
pub(crate) mod cf_html;
pub(crate) mod cleanup;
mod detect;
mod editor_hint;
mod file_icon_store;
pub(crate) mod file_thumbnail;
mod guard;
mod icon;
mod image_convert;
pub(crate) mod image_edit;
pub(crate) mod ingest;
pub(crate) mod link_preview;
pub(crate) mod ocr;
pub(crate) mod paste;
pub mod pause;
mod payload;
pub(crate) mod qr;
mod read;
pub(crate) mod secrets;
mod sound;
mod source;
mod storage;
pub(crate) mod ticket;
pub(crate) mod transform;
pub mod trash;
mod updated;
pub(crate) mod view;
mod watcher;
mod write;

pub use app_store::AppIconStore;
pub use apps_registry::{
    add_app_from_path, delete_unreferenced_apps, list_picker_apps, AppsRegistry,
};
pub use blob::is_hash_png_name;
pub use capture_boundary::WatcherPause;
pub use detect::sanitize_css_color;
pub use file_icon_store::FileIconStore;
pub use guard::WritebackGuard;
pub use icon::{get_icon_cache_key, icon_png, DIR_CACHE_KEY};
#[cfg(test)]
pub use ingest::build_item;
pub use ingest::build_item_with_settings;
pub use payload::{ClipboardPayload, ImagePayload, TextPayload};
pub use sound::play_copy_sound;
pub use storage::{ImageStore, FILE_THUMBNAILS_DIR};
pub use trash::{finalize_pending, DeletedItems};
pub use updated::{emit_updated, ClipboardUpdated};
pub(crate) use watcher::is_excluded;
pub(crate) use watcher::persist_and_notify;
pub use watcher::{init, CLIPBOARD_TEXT_EDITED_EVENT};
pub use write::{write_html_text, write_plain_text, write_to_clipboard};

#[cfg(test)]
pub(crate) mod test_lock {
    use std::sync::{Mutex, MutexGuard};

    use crate::core::sync::LockExt;

    /// The system clipboard is one global resource: tests that touch it cannot run in parallel
    /// (they would overwrite each other and flake). They all hold this lock to run one at a time.
    static LOCK: Mutex<()> = Mutex::new(());

    /// Takes the serial lock. A poisoned lock (a previous holder panicked) is used anyway:
    /// it only serializes, the inner `()` has no state to break.
    pub fn serial() -> MutexGuard<'static, ()> {
        LOCK.lock_or_recover()
    }
}
