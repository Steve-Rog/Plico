//! The `clipboard://updated` event: one payload type and one emitter for every history change the
//! list must hear about (a copy, a reuse, an import, a cleanup, an undo-delete).
//! The TS mirror is `ClipboardUpdatedPayload` in `src/types/clipboard.ts`.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::db::models::ClipboardKind;

/// Event name; `TAURI_EVENT.CLIPBOARD_UPDATED` in `src/constants/events.ts`.
pub const CLIPBOARD_UPDATED_EVENT: &str = "clipboard://updated";

/// Payload of [`CLIPBOARD_UPDATED_EVENT`]. Absent fields (`None`, `false`) are left out of the
/// JSON; the frontend only checks them for truthiness (and `cleanup` for presence).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardUpdated {
    /// The item copied or reused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<ClipboardKind>,
    /// A LAN receive may read cached link previews during the refresh.
    #[serde(skip_serializing_if = "is_false")]
    pub cache_only_previews: bool,
    /// The copy matched an existing item, which moved to the top.
    #[serde(skip_serializing_if = "is_false")]
    pub deduplicated: bool,
    /// Pinboards affected by a live copy; omitted when its membership is unknown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_ids: Option<Vec<String>>,
    /// Items removed by a cleanup: the scheduled one, or the user's clear when `cleared` is set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleanup: Option<u64>,
    /// The user cleared the history (not the scheduled cleanup): the list goes back to the start.
    #[serde(skip_serializing_if = "is_false")]
    pub cleared: bool,
    /// The history was replaced or merged (backup, EcoPaste import, data folder move).
    #[serde(skip_serializing_if = "is_false")]
    pub imported: bool,
    /// An undo-delete brought this id back; the list reloads and selects it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored: Option<String>,
}

impl ClipboardUpdated {
    /// A new copy, or one that matched an existing item (`deduplicated`).
    pub fn copied(
        id: &str,
        kind: ClipboardKind,
        deduplicated: bool,
        group_ids: Option<Vec<String>>,
    ) -> Self {
        Self {
            id: Some(id.to_owned()),
            kind: Some(kind),
            deduplicated,
            group_ids,
            ..Self::default()
        }
    }

    /// A committed LAN receive refreshes History with cached link previews only.
    pub(crate) fn received(id: &str, kind: ClipboardKind, deduplicated: bool) -> Self {
        Self {
            cache_only_previews: true,
            ..Self::copied(id, kind, deduplicated, None)
        }
    }

    /// An item pasted again from the history moved to the top.
    pub fn reused(id: &str, kind: ClipboardKind) -> Self {
        Self::copied(id, kind, true, None)
    }

    /// The history changed wholesale; `imported` false is a plain reload.
    pub fn imported(imported: bool) -> Self {
        Self {
            imported,
            ..Self::default()
        }
    }

    /// `removed` items went in a cleanup; `cleared` when the user wiped the history.
    pub fn cleanup(removed: u64, cleared: bool) -> Self {
        Self {
            cleanup: Some(removed),
            cleared,
            ..Self::default()
        }
    }

    /// An undo-delete restored `id`.
    pub fn restored(id: &str) -> Self {
        Self {
            restored: Some(id.to_owned()),
            ..Self::default()
        }
    }
}

/// Emits [`CLIPBOARD_UPDATED_EVENT`] to every window; a failure is only logged.
pub fn emit_updated(app: &AppHandle, payload: ClipboardUpdated) {
    if let Err(err) = app.emit(CLIPBOARD_UPDATED_EVENT, payload) {
        log::warn!("emit {CLIPBOARD_UPDATED_EVENT} failed: {err}");
    }
}

/// `skip_serializing_if` helper: serde passes the field by reference.
fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn wire(payload: ClipboardUpdated) -> serde_json::Value {
        serde_json::to_value(payload).unwrap()
    }

    #[test]
    fn every_case_keeps_the_shape_the_frontend_reads() {
        assert_eq!(
            wire(ClipboardUpdated::copied(
                "a",
                ClipboardKind::Text,
                false,
                Some(vec!["g".into()])
            )),
            json!({ "id": "a", "kind": "text", "groupIds": ["g"] })
        );
        assert_eq!(
            wire(ClipboardUpdated::copied(
                "a",
                ClipboardKind::Image,
                true,
                None
            )),
            json!({ "id": "a", "kind": "image", "deduplicated": true })
        );
        assert_eq!(
            wire(ClipboardUpdated::reused("a", ClipboardKind::Files)),
            json!({ "id": "a", "kind": "files", "deduplicated": true })
        );
        assert_eq!(
            wire(ClipboardUpdated::imported(true)),
            json!({ "imported": true })
        );
        assert_eq!(wire(ClipboardUpdated::imported(false)), json!({}));
        assert_eq!(
            wire(ClipboardUpdated::received("a", ClipboardKind::Text, true)),
            json!({ "id": "a", "kind": "text", "deduplicated": true, "cacheOnlyPreviews": true })
        );
        assert_eq!(
            wire(ClipboardUpdated::cleanup(0, false)),
            json!({ "cleanup": 0 })
        );
        assert_eq!(
            wire(ClipboardUpdated::cleanup(3, true)),
            json!({ "cleanup": 3, "cleared": true })
        );
        assert_eq!(
            wire(ClipboardUpdated::restored("r")),
            json!({ "restored": "r" })
        );
    }
}
