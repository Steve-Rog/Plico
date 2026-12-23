/**
 * Payload types of the Tauri commands, mirroring the Rust `serde` structs.
 */

import type {
  ClipboardAction,
  ClipboardKind,
  ClipboardSubKind,
} from "@/types/clipboard";

export interface PreviewAnchorRect {
  left: number;
  pointerY?: number;
  top: number;
  width: number;
  height: number;
}

export interface ContextSubmenuAnchor {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * A submenu row: a pinboard, a device of "send to", or a row that sends its own `action` (a
 * "paste as" format, "add device").
 */
export interface ContextSubmenuGroupInput {
  action?: ClipboardAction;
  checked: boolean;
  /** Muted text after the label, never truncated. */
  detail?: string;
  disabled: boolean;
  /** An explanation over two lines instead of a normal row. */
  hint: boolean;
  id: string;
  label: string;
  separatorBefore: boolean;
}

export interface ContextMenuItemPayload {
  action: ClipboardAction;
  label: string;
  accelerator: string | null;
  groups?: ContextSubmenuGroupInput[];
}

export interface ContextMenuShowPayload {
  itemId: string;
  isFavorite: boolean;
  isPinned: boolean;
  groups: Array<Array<ContextMenuItemPayload>>;
  /**
   * Row highlighted when the menu opens: the first one from Shift+F10 / the Menu key, the last
   * "paste as" format from ⌥ / Alt+Enter, none under the mouse.
   */
  highlightIndex: number | null;
}

export interface ShowContextSubmenuInput {
  action: ClipboardAction;
  anchor: ContextSubmenuAnchor;
  groups: ContextSubmenuGroupInput[];
  itemId: string;
  /** Opened from the keyboard: the first row that can be picked starts highlighted. */
  highlightFirst?: boolean;
}

export interface ClipboardPreviewState {
  requestId: number;
  sessionId: number;
  itemId: string;
  anchor: PreviewAnchorRect;
  scaleFactor: number;
  workArea: {
    x: number;
    y: number;
    width: number;
    height: number;
  };
  clipboardWindow: {
    x: number;
    y: number;
    width: number;
    height: number;
  } | null;
  layout: ClipboardPreviewLayout;
}

export interface ClipboardPreviewRect {
  left: number;
  top: number;
  width: number;
  height: number;
}

export type ClipboardPreviewPlacement = "right" | "left" | "bottom" | "top";

export interface ClipboardPreviewLayout {
  overlayRect: ClipboardPreviewRect;
  sourceRect: ClipboardPreviewRect;
  panelRect: ClipboardPreviewRect;
  placement: ClipboardPreviewPlacement;
}

export interface ClipboardPreviewFileEntry {
  path: string;
  name: string;
  isDir: boolean;
  isImage: boolean;
  exists: boolean;
  size: number | null;
  iconPath?: string;
}

export interface ClipboardPreviewPayload {
  id: string;
  kind: ClipboardKind;
  subKind: ClipboardSubKind | null;
  createdAt: string;
  updatedAt: string;
  text: string | null;
  imagePath: string | null;
  imageWidth: number | null;
  imageHeight: number | null;
  size: number | null;
  isSensitive: boolean;
  imageExists: boolean;
  files: ClipboardPreviewFileEntry[];
  totalFiles: number;
  /** Name of the programming language of copied code, when known. */
  codeLanguageName: string | null;
  /** The first lines of `text` as colored code (sanitized before rendering); later lines are
   * plain. */
  codeLines: string[] | null;
  /** Name of the LAN device when the card was received. */
  sourceDeviceName: string | null;
}

export interface StorageUsage {
  totalBytes: number;
  databaseBytes: number;
  resourcesBytes: number;
  settingsBytes: number;
}

export interface CleanCacheResult {
  removedFiles: number;
  removedBytes: number;
  storageUsage: StorageUsage;
}

export interface StorageLocation {
  currentPath: string;
  defaultPath: string;
  isCustom: boolean;
}

export interface ChangeStorageLocationResult {
  location: StorageLocation;
  storageUsage: StorageUsage;
}

export type PreferenceDirectoryTarget = "data" | "logs";

export type BackupExportMode = "encrypted" | "plain";

export type BackupContainerMode = "encrypted" | "plain";

export type BackupReceiveSource = "dragDrop" | "openFile";

export type BackupImportStrategy = "merge" | "overwrite";

export interface ExportHistoryBackupOptions {
  mode: BackupExportMode;
  password?: string;
}

export interface ExportHistoryBackupResult {
  path: string;
  totalBytes: number;
  itemCount: number;
  textCount: number;
  imageCount: number;
  filesCount: number;
  resourceBytes: number;
  exportedAt: string;
  mode: BackupExportMode;
}

export interface InspectHistoryBackupInput {
  path: string;
  source?: BackupReceiveSource;
}

export interface ImportHistoryBackupInput {
  path: string;
  password?: string;
}

export interface ImportHistoryBackupOptions {
  strategy: BackupImportStrategy;
}

export interface ImportHistoryBackupResult {
  strategy: BackupImportStrategy;
  importedItems: number;
  skippedItems: number;
  importedResources: number;
  importedSettings: boolean;
  requiresRestart: boolean;
}

export interface BackupReceivedPayload {
  path: string;
  source: BackupReceiveSource;
  mode: BackupContainerMode;
}

export type WindowLifecyclePhase =
  | "notCreated"
  | "created"
  | "ready"
  | "visible"
  | "hiddenWarm"
  | "dormant"
  | "destroyPending"
  | "destroyed";

export interface WindowLifecycleSnapshot {
  label: string;
  phase: WindowLifecyclePhase;
  generation: number;
  visible: boolean;
  retainPolicy: "permanent" | "destroyWhenIdle";
  dirtyOwnerCount: number;
  keepaliveCount: number;
  hiddenForMs: number | null;
  lastActiveAgoMs: number;
}

export interface AdminLaunchStatus {
  configured: boolean;
  runningAsAdmin: boolean;
  taskReady: boolean;
  /** False when non-administrators can change Plico's files: each elevated launch asks UAC. */
  executableProtected: boolean;
  /**
   * Tasks of "Run as administrator" are left that this process (not elevated) cannot delete:
   * the setting is off or `executableProtected` is false. `removeStaleAdminTasks` deletes them.
   */
  staleTasks: boolean;
}

export interface OnboardingLegacyDataDetection {
  found: boolean;
  favoriteItemCount: number;
  importableDatabase: string | null;
  importableItemCount: number;
  normalItemCount: number;
  databaseFiles: string[];
  checkedAt: string;
  path: string | null;
  scanMessages: string[];
}

export type LegacyImportSelection = "normal" | "favorite";

export interface OnboardingLegacyImportResult {
  importedAt: string;
  importedFavorite: number;
  importedNormal: number;
  imported: number;
  selectedTypes: LegacyImportSelection[];
  skipped: number;
}

/**
 * What the text editor window edits (`window::text_editor::TextEditorSession` in Rust).
 */
export interface TextEditorSession {
  /**
   * New for every open, so a stale text load can be dropped.
   */
  sessionId: number;
  itemId: string;
  /**
   * HTML / RTF item: saved as plain text, the editor warns about it.
   */
  richText: boolean;
}

/**
 * A newer Plico release for this platform, from the daily update check (`update://available`).
 */
export interface AvailableUpdate {
  version: string;
  /** Plain text, already cut to a short paragraph by Rust. */
  notes: string;
  url: string;
}

/**
 * Self-update progress (`update://progress`); `null` when no install is running.
 */
export interface UpdateProgress {
  downloaded: number;
  /** Package size, when the server sent it. */
  total: number | null;
  /** Downloaded and verified: the installer runs and Plico restarts. */
  installing: boolean;
}

/** How long a capture pause picked in the tray panel lasts. */
export type PauseLength = "quarterHour" | "hour" | "tomorrow" | "untilResumed";

export interface CapturePause {
  paused: boolean;
  /** When a timed pause ends (ISO date); null lasts until the user resumes. */
  until: string | null;
}

/** Buttons of the tray panel that run a tray menu entry in Rust. */
export type TrayAction =
  | "close"
  | "openShelf"
  | "openPreferences"
  | "checkUpdate"
  | "installUpdate"
  | "website"
  | "sourceCode"
  | "relaunch"
  | "quit";
