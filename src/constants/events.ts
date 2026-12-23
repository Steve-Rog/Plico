/**
 * Constants for events emitted by Rust or between webviews.
 * Names have the form `domain://action` (see AGENTS.md).
 */
export const TAURI_EVENT = {
  BACKUP_RECEIVED: "backup://received",
  CLIPBOARD_GROUPS_UPDATED: "clipboard-groups://updated",
  CLIPBOARD_MENU_ACTION: "clipboard://menu-action",
  CLIPBOARD_OCR_UPDATED: "clipboard://ocr-updated",
  CLIPBOARD_PAUSE: "clipboard://pause",
  CLIPBOARD_TEXT_EDITED: "clipboard://text-edited",
  CLIPBOARD_UPDATED: "clipboard://updated",
  CONTEXT_MENU_SHOW: "context-menu://show",
  CONTEXT_SUBMENU_KEY: "context-submenu://key",
  CONTEXT_SUBMENU_SHOW: "context-submenu://show",
  DRAG_OUT_ENDED: "drag-out://ended",
  DRAG_OUT_MOVED: "drag-out://moved",
  KEYBOARD_MENU_NAV: "keyboard://menu-nav",
  KEYBOARD_NAV: "keyboard://nav",
  LAN_PAIRING: "lan://pairing",
  LAN_PEERS: "lan://peers",
  LAN_STATUS: "lan://status",
  LINK_PREVIEW_UPDATED: "link-preview://updated",
  PASTE_STACK_UPDATED: "paste-stack://updated",
  PREFERENCE_HIGHLIGHT_SETTING: "preference://highlight-setting",
  PREVIEW_UPDATED: "preview://updated",
  SETTINGS_UPDATED: "settings://updated",
  SHORTCUT_CONFLICT: "shortcut://conflict",
  TEXT_EDITOR_SESSION: "text-editor://session",
  UPDATE_AVAILABLE: "update://available",
  UPDATE_PROGRESS: "update://progress",
  WINDOW_BEFORE_DESTROY: "window://before-destroy",
  WINDOW_VISIBILITY: "window://visibility",
} as const;
