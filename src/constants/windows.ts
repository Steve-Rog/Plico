/**
 * Tauri window label constants.
 */
export const WINDOW_LABEL = {
  /**
   * The shelf (clipboard history).
   */
  CLIPBOARD: "clipboard",
  /**
   * Custom context-menu window (Windows only, avoiding muda `TrackPopupMenu` stealing focus).
   */
  CONTEXT_MENU: "context-menu",
  /**
   * Custom context submenu window on Windows.
   */
  CONTEXT_SUBMENU: "context-submenu",
  /**
   * First-launch onboarding window.
   */
  ONBOARDING: "onboarding",
  /**
   * Floating Paste Stack panel.
   */
  PASTE_STACK: "paste-stack",
  /**
   * Preferences window.
   */
  PREFERENCE: "preference",
  /**
   * System-level clipboard preview overlay window.
   */
  PREVIEW: "clipboard-preview",
  /**
   * Text editor window above the shelf.
   */
  TEXT_EDITOR: "text-editor",
  /**
   * Panel under the tray icon.
   */
  TRAY_PANEL: "tray-panel",
} as const;
