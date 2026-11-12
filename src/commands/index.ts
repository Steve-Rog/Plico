/**
 * The frontend's only entry point for Tauri commands (one per module in Rust
 * `src-tauri/src/commands/`).
 *
 * Rules:
 * - each `#[tauri::command]` has **exactly one** TS wrapper here, named like the Rust function in
 *   camelCase.
 * - callers always `import { foo } from "@/commands"`; **never** a bare `invoke` or the
 *   `TAURI_COMMAND` constants.
 * - errors are handled here in one place: on failure log + antd message error toast,
 *   then rethrow. Callers use `try/catch` only to decide what to do on success; **no second
 *   error toast**.
 */

import { invoke } from "@tauri-apps/api/core";
import { UNDO_DELETE_KEYS } from "@/constants/clipboardShortcuts";
import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import { settingsState } from "@/stores/settings";
import type {
  ClipboardAction,
  ClipboardApp,
  ClipboardGroupInput,
  ClipboardGroupRecord,
  ClipboardItem,
  ClipboardItemPage,
  ClipboardItemQuery,
  ClipboardKind,
  ClipboardSubKind,
  UpdateNoteResult,
} from "@/types/clipboard";
import type { Settings, SettingsPatch } from "@/types/settings";
import { getMessageApi, getModalApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { log } from "@/utils/log";
import { formatRecordedShortcut } from "@/utils/shortcut";
import { confirmClearClipboardItems } from "./confirmClearClipboardItems";

/**
 * Shape of the serialized Rust `AppError`: `kind` to branch on the variant, `message` for the
 * user.
 */
interface AppError {
  kind: string;
  message: string;
}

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

export interface ContextSubmenuGroupInput {
  checked: boolean;
  id: string;
  label: string;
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
}

export interface ShowContextSubmenuInput {
  action: ClipboardAction;
  anchor: ContextSubmenuAnchor;
  groups: ContextSubmenuGroupInput[];
  itemId: string;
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

export interface UpdateMetadata {
  currentVersion: string;
  version: string;
  date: string | null;
  body: string | null;
  target: string;
  downloadUrl: string;
  downloaded: boolean;
}

export interface AppUpdateStatus {
  currentVersion: string;
  update: UpdateMetadata | null;
}

export interface AdminLaunchStatus {
  configured: boolean;
  runningAsAdmin: boolean;
  taskReady: boolean;
}

export interface UpdateDownloadProgress {
  downloaded: number;
  total: number | null;
  progress: number | null;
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
 * Normalizes whatever an invoke rejects with into an `AppError` the frontend can show.
 */
const toAppError = (error: unknown): AppError => {
  if (
    typeof error === "object" &&
    error !== null &&
    "kind" in error &&
    "message" in error
  ) {
    return error as AppError;
  }

  return { kind: "Unknown", message: String(error) };
};

/**
 * Common invoke wrapper: on failure → log + toast + rethrow.
 * `label` is used in the toast ("xxx failed: message").
 */
const call = async <T>(
  command: string,
  labelKey: string,
  args?: Record<string, unknown>,
): Promise<T> => {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    const appError = toAppError(error);

    log.error(`invoke ${command} failed`, appError);
    getMessageApi().error(
      i18n.t("commands:error", {
        label: i18n.t(labelKey),
        message: appError.message,
      }),
    );

    throw appError;
  }
};

/**
 * Fetches the first settings snapshot; later updates come with the `settings://updated` event.
 */
export const getSettings = () => {
  return call<Settings>(
    TAURI_COMMAND.GET_SETTINGS,
    "commands:labels.loadSettings",
  );
};

/**
 * Windows "run as administrator" state: the setting, the current process rights and the
 * scheduled task.
 */
export const getRunAsAdminStatus = () => {
  return call<AdminLaunchStatus>(
    TAURI_COMMAND.GET_RUN_AS_ADMIN_STATUS,
    "commands:labels.loadRunAsAdminStatus",
  );
};

/**
 * Saves whether the app should start with administrator rights.
 */
export const setRunAsAdmin = (enabled: boolean) => {
  return call<Settings>(
    TAURI_COMMAND.SET_RUN_AS_ADMIN,
    "commands:labels.setRunAsAdmin",
    { enabled },
  );
};

/**
 * Starts a new elevated process; on success Rust exits the current one.
 */
export const restartAsAdmin = () => {
  return call<void>(
    TAURI_COMMAND.RESTART_AS_ADMIN,
    "commands:labels.restartAsAdmin",
  );
};

/** The open "restart for the language" modal, so a second language change replaces it. */
let languageRestartModal: { destroy: () => void } | undefined;

/**
 * After a language change on macOS: when the system's own text (menu bar, open panels) still
 * shows the previous language, offers to restart Plico so the whole app speaks one language.
 * The modal uses `language` directly: the UI may not have switched yet when it opens.
 */
export const offerRestartForLanguage = async (language: string) => {
  if (!isMac) return;

  languageRestartModal?.destroy();
  languageRestartModal = void 0;

  let needsRestart = false;
  try {
    needsRestart = await invoke<boolean>(
      TAURI_COMMAND.SYSTEM_LANGUAGE_NEEDS_RESTART,
    );
  } catch (error) {
    log.warn("check system language failed", error);

    return;
  }
  if (!needsRestart) return;

  const t = i18n.getFixedT(language, "commands");

  const restart = async () => {
    try {
      await call<void>(TAURI_COMMAND.RESTART_APP, "commands:labels.restartApp");
    } catch (error) {
      log.warn("restart app failed", error);
    }
  };

  languageRestartModal = getModalApi().confirm({
    cancelText: t("languageRestart.later"),
    centered: true,
    content: t("languageRestart.content"),
    okText: t("languageRestart.ok"),
    onOk: restart,
    title: t("languageRestart.title"),
  });
};

/**
 * Creates and shows the first-launch onboarding window.
 */
export const openOnboarding = () => {
  return call<void>(
    TAURI_COMMAND.OPEN_ONBOARDING,
    "commands:labels.openOnboarding",
  );
};

/**
 * Saves the current onboarding step, to resume after closing midway.
 */
export const setOnboardingStep = (step: number) => {
  return call<Settings>(
    TAURI_COMMAND.SET_ONBOARDING_STEP,
    "commands:labels.saveOnboarding",
    { step },
  );
};

/**
 * Marks onboarding done and opens the shelf.
 */
export const finishOnboarding = () => {
  return call<Settings>(
    TAURI_COMMAND.FINISH_ONBOARDING,
    "commands:labels.finishOnboarding",
  );
};

/**
 * Looks for old EcoPaste data folders, read-only, without importing.
 */
export const detectLegacyData = () => {
  return call<OnboardingLegacyDataDetection>(
    TAURI_COMMAND.DETECT_LEGACY_DATA,
    "commands:labels.detectLegacyData",
  );
};

/**
 * Imports old ordinary and/or favorite items as the user chose.
 */
export const importLegacyData = async (types: LegacyImportSelection[]) => {
  const result = await call<OnboardingLegacyImportResult>(
    TAURI_COMMAND.IMPORT_LEGACY_DATA,
    "commands:labels.importLegacyData",
    { types },
  );

  getMessageApi().success(
    i18n.t("commands:messages.legacyDataImported", {
      imported: result.imported,
      skipped: result.skipped,
    }),
  );

  return result;
};

/**
 * Pauses the global shortcuts while a shortcut is recorded, so old bindings do not fire.
 */
export const suspendGlobalShortcuts = () => {
  return call<void>(
    TAURI_COMMAND.SUSPEND_GLOBAL_SHORTCUTS,
    "commands:labels.suspendGlobalShortcuts",
  );
};

/**
 * Registers the global shortcuts again from Rust's current settings; after recording ends, is
 * cancelled or loses focus.
 */
export const resumeGlobalShortcuts = () => {
  return call<void>(
    TAURI_COMMAND.RESUME_GLOBAL_SHORTCUTS,
    "commands:labels.resumeGlobalShortcuts",
  );
};

/**
 * Sends a settings patch; after saving, Rust broadcasts `settings://updated` and every window
 * refreshes its mirror.
 */
export const updateSettings = (patch: SettingsPatch) => {
  return call<Settings>(
    TAURI_COMMAND.UPDATE_SETTINGS,
    "commands:labels.saveSettings",
    { patch },
  );
};

/**
 * Resets every preference to its default; history and resource files are untouched.
 */
export const resetSettings = async () => {
  const settings = await call<Settings>(
    TAURI_COMMAND.RESET_SETTINGS,
    "commands:labels.resetSettings",
  );

  getMessageApi().success(i18n.t("commands:messages.settingsReset"));

  return settings;
};

/**
 * Opens the software update window.
 */
export const openUpdateWindow = () => {
  return call<void>(
    TAURI_COMMAND.OPEN_UPDATE_WINDOW,
    "commands:labels.openUpdateWindow",
  );
};

/**
 * Reads the current update state; no network request.
 */
export const getUpdateStatus = () => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.GET_UPDATE_STATUS,
    "commands:labels.loadUpdateStatus",
  );
};

/**
 * Checks for updates by hand.
 */
export const checkForUpdates = () => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.CHECK_FOR_UPDATES,
    "commands:labels.checkForUpdates",
  );
};

/**
 * Downloads and verifies the update package; progress comes through `update://progress`.
 */
export const downloadUpdate = (version: string) => {
  return call<UpdateMetadata>(
    TAURI_COMMAND.DOWNLOAD_UPDATE,
    "commands:labels.downloadUpdate",
    { version },
  );
};

/**
 * Installs the downloaded update. The Tauri updater restarts / quits the app as the platform
 * needs.
 */
export const installUpdate = (version: string) => {
  return call<void>(
    TAURI_COMMAND.INSTALL_UPDATE,
    "commands:labels.installUpdate",
    { version },
  );
};

/**
 * Skips the version found.
 */
export const skipUpdateVersion = (version: string) => {
  return call<AppUpdateStatus>(
    TAURI_COMMAND.SKIP_UPDATE_VERSION,
    "commands:labels.skipUpdateVersion",
    { version },
  );
};

/**
 * Sizes of the local database, resource cache and settings file.
 */
export const getStorageUsage = () => {
  return call<StorageUsage>(
    TAURI_COMMAND.GET_STORAGE_USAGE,
    "commands:labels.loadStorageUsage",
  );
};

/**
 * The current data folder.
 */
export const getStorageLocation = () => {
  return call<StorageLocation>(
    TAURI_COMMAND.GET_STORAGE_LOCATION,
    "commands:labels.loadStorageLocation",
  );
};

/**
 * Moves the data under the parent folder the user picked and switches the running app to it.
 */
export const changeStorageLocation = async (targetParentDir: string) => {
  const result = await call<ChangeStorageLocationResult>(
    TAURI_COMMAND.CHANGE_STORAGE_LOCATION,
    "commands:labels.changeStorageLocation",
    { targetParentDir },
  );

  getMessageApi().success(i18n.t("commands:messages.storageLocationChanged"));

  return result;
};

/**
 * Moves the data back to the default folder and switches the running app to it.
 */
export const resetStorageLocation = async () => {
  const result = await call<ChangeStorageLocationResult>(
    TAURI_COMMAND.RESET_STORAGE_LOCATION,
    "commands:labels.resetStorageLocation",
  );

  getMessageApi().success(i18n.t("commands:messages.storageLocationReset"));

  return result;
};

/**
 * Cleans resource cache files no history item or resource index refers to.
 */
export const cleanResourceCache = async () => {
  const result = await call<CleanCacheResult>(
    TAURI_COMMAND.CLEAN_RESOURCE_CACHE,
    "commands:labels.cleanCache",
  );

  const messageKey =
    result.removedFiles === 0 && result.removedBytes === 0
      ? "commands:messages.cacheAlreadyClean"
      : "commands:messages.cacheCleaned";

  getMessageApi().success(
    i18n.t(messageKey, {
      count: result.removedFiles,
      size: formatCommandBytes(result.removedBytes),
    }),
  );

  return result;
};

/**
 * Opens a fixed local folder from Preferences: the data folder or the log folder.
 */
export const openPreferenceDirectory = (target: PreferenceDirectoryTarget) => {
  return call<void>(
    TAURI_COMMAND.OPEN_PREFERENCE_DIRECTORY,
    "commands:labels.openDirectory",
    {
      target,
    },
  );
};

/**
 * Exports the history database, resources and settings as a `.plicobak` backup.
 */
export const exportHistoryBackup = async (
  targetPath: string,
  options: ExportHistoryBackupOptions,
) => {
  const result = await call<ExportHistoryBackupResult>(
    TAURI_COMMAND.EXPORT_HISTORY_BACKUP,
    "commands:labels.exportBackup",
    {
      options,
      targetPath,
    },
  );

  getMessageApi().success(
    i18n.t("commands:messages.backupExported", {
      count: result.itemCount,
      size: formatCommandBytes(result.totalBytes),
    }),
  );

  return result;
};

/**
 * Recognizes a `.plicobak` file and hands it to the Preferences import dialog.
 */
export const inspectHistoryBackup = (input: InspectHistoryBackupInput) => {
  return call<BackupContainerMode>(
    TAURI_COMMAND.INSPECT_HISTORY_BACKUP,
    "commands:labels.inspectBackup",
    { input },
  );
};

/**
 * Takes the backup-received event Rust kept while Preferences was being rebuilt, for the first
 * render after the rebuild.
 * When a backup is opened after Preferences was released for being idle, the event cannot reach
 * a frontend not mounted yet, so it is pulled here.
 * No toast on failure: an internal catch-up signal, only logged.
 */
export const takePendingBackup = async () => {
  try {
    return await invoke<BackupReceivedPayload | null>(
      TAURI_COMMAND.TAKE_PENDING_BACKUP,
    );
  } catch (error) {
    log.error("take pending backup failed", toAppError(error));

    return null;
  }
};

/**
 * Opens Preferences on a given setting. Works also after Preferences was released for being idle
 * (it is rebuilt, then scrolls),
 * instead of the frontend's `showWindow` + `emitTo` (the rebuild is async and loses the event).
 */
export const openPreferenceWithHighlight = (settingId: string) => {
  return call<void>(
    TAURI_COMMAND.OPEN_PREFERENCE_WITH_HIGHLIGHT,
    "commands:labels.openWindow",
    { settingId },
  );
};

/**
 * Takes the highlight target Rust kept while Preferences was being rebuilt, to scroll after the
 * rebuild.
 * No toast on failure: an internal catch-up signal, only logged.
 */
export const takePendingPreferenceHighlight = async () => {
  try {
    return await invoke<string | null>(
      TAURI_COMMAND.TAKE_PENDING_PREFERENCE_HIGHLIGHT,
    );
  } catch (error) {
    log.error("take pending preference highlight failed", toAppError(error));

    return null;
  }
};

/**
 * Imports history and/or settings from a `.plicobak` backup.
 */
export const importHistoryBackup = async (
  input: ImportHistoryBackupInput,
  options: ImportHistoryBackupOptions,
) => {
  const result = await call<ImportHistoryBackupResult>(
    TAURI_COMMAND.IMPORT_HISTORY_BACKUP,
    "commands:labels.importBackup",
    {
      input,
      options,
    },
  );

  getMessageApi().success(
    i18n.t(
      result.strategy === "overwrite"
        ? "commands:messages.backupOverwriteImported"
        : "commands:messages.backupImported",
      {
        imported: result.importedItems,
        skipped: result.skippedItems,
      },
    ),
  );

  return result;
};

/**
 * Light byte formatting for command toasts, so the Preferences utilities do not depend on this
 * module.
 */
const formatCommandBytes = (bytes: number) => {
  if (bytes < 1024) return `${bytes} B`;

  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unitIndex = 0;

  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }

  return `${value.toFixed(value >= 10 ? 1 : 2)} ${units[unitIndex]}`;
};

/**
 * Opens an external web page, checked by Rust, in the default browser.
 */
export const openExternalUrl = (url: string) => {
  return call<void>(
    TAURI_COMMAND.OPEN_EXTERNAL_URL,
    "commands:labels.openLink",
    { url },
  );
};

/**
 * Reads the real launch-at-login state (auto-launch backend).
 */
export const getAutostart = () => {
  return call<boolean>(
    TAURI_COMMAND.GET_AUTOSTART,
    "commands:labels.loadAutostart",
  );
};

/**
 * Sets the real launch-at-login state; Preferences updates it together with `general.autoStart`.
 */
export const setAutostart = (enabled: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_AUTOSTART,
    "commands:labels.setAutostart",
    {
      enabled,
    },
  );
};

/**
 * Apps that have items in the history, newest use first; feeds the app filter chip.
 */
export const listHistoryApps = () => {
  return call<ClipboardApp[]>(
    TAURI_COMMAND.LIST_HISTORY_APPS,
    "commands:labels.loadApps",
  );
};

/**
 * Apps that can be filtered: the ones known to the DB plus the running apps.
 */
export const listAllApps = () => {
  return call<ClipboardApp[]>(
    TAURI_COMMAND.LIST_ALL_APPS,
    "commands:labels.loadApps",
  );
};

/**
 * Adds a source app by hand and returns the stored app.
 */
export const addClipboardAppFromPath = (path: string) => {
  return call<ClipboardApp>(
    TAURI_COMMAND.ADD_CLIPBOARD_APP_FROM_PATH,
    "commands:labels.addApp",
    { path },
  );
};

/**
 * Deletes source apps no history item refers to and returns the deleted ids.
 */
export const deleteUnreferencedClipboardApps = (ids: string[]) => {
  return call<string[]>(
    TAURI_COMMAND.DELETE_UNREFERENCED_CLIPBOARD_APPS,
    "commands:labels.deleteApps",
    { ids },
  );
};

/**
 * List query; returns the page + total + `hasMore`, shared by list paging and the footer.
 */
export const listClipboardItems = (query: ClipboardItemQuery) => {
  return call<ClipboardItemPage>(
    TAURI_COMMAND.LIST_CLIPBOARD_ITEMS,
    "commands:labels.loadClipboardList",
    { query },
  );
};

/**
 * Lists the custom pinboards; callers decide whether to filter hidden ones.
 */
export const listClipboardGroups = () => {
  return call<ClipboardGroupRecord[]>(
    TAURI_COMMAND.LIST_CLIPBOARD_GROUPS,
    "commands:labels.loadClipboardGroups",
  );
};

/**
 * Creates a custom pinboard.
 */
export const createClipboardGroup = async (input: ClipboardGroupInput) => {
  const group = await call<ClipboardGroupRecord>(
    TAURI_COMMAND.CREATE_CLIPBOARD_GROUP,
    "commands:labels.saveClipboardGroup",
    { input },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupSaved"));

  return group;
};

/**
 * Updates a custom pinboard.
 */
export const updateClipboardGroup = async (
  id: string,
  input: ClipboardGroupInput,
) => {
  await call<void>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_GROUP,
    "commands:labels.saveClipboardGroup",
    { id, input },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupSaved"));
};

/**
 * Saves the order of the custom pinboards and which ones the shelf shows.
 */
export const updateClipboardGroupsLayout = async (
  order: string[],
  visibleIds: string[],
) => {
  await call<void>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_GROUPS_LAYOUT,
    "commands:labels.saveClipboardGroupsLayout",
    { input: { order, visibleIds } },
  );

  getMessageApi().success(
    i18n.t("commands:messages.clipboardGroupsLayoutSaved"),
  );
};

/**
 * Deletes a custom pinboard.
 */
export const deleteClipboardGroup = async (id: string) => {
  await call<void>(
    TAURI_COMMAND.DELETE_CLIPBOARD_GROUP,
    "commands:labels.deleteClipboardGroup",
    { id },
  );

  getMessageApi().success(i18n.t("commands:messages.clipboardGroupDeleted"));
};

/** Set `quiet` when the caller shows its own confirmation message. */
interface QuietOption {
  quiet?: boolean;
}

/**
 * Adds the item to a pinboard or removes it (an item can be in several pinboards).
 * Returns whether the item is in the pinboard afterwards.
 */
export const toggleClipboardItemGroup = async (
  id: string,
  groupId: string,
  options?: QuietOption,
) => {
  const member = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_GROUP,
    "commands:labels.toggleItemGroup",
    { groupId, id },
  );

  if (!options?.quiet) {
    getMessageApi().success(
      i18n.t(
        member
          ? "commands:messages.itemAddedToGroup"
          : "commands:messages.itemRemovedFromGroup",
      ),
    );
  }

  return member;
};

/**
 * Reads the SVG file picked in the Tauri dialog.
 */
export const importClipboardGroupSvg = (path: string) => {
  return call<string>(
    TAURI_COMMAND.IMPORT_CLIPBOARD_GROUP_SVG,
    "commands:labels.importClipboardGroupSvg",
    { path },
  );
};

/**
 * Opens an item's URL: with `mailto = true` Rust adds `mailto:`.
 * For the context menu's "open link / send email".
 */
export const openClipboardItemLink = (id: string, mailto: boolean) => {
  return call<void>(
    TAURI_COMMAND.OPEN_CLIPBOARD_ITEM_LINK,
    "commands:labels.openLink",
    {
      id,
      mailto,
    },
  );
};

/**
 * Shows the item's file in the system file manager; Rust picks the path by kind (files: the
 * first, text: the content).
 */
export const revealClipboardItem = (id: string) => {
  return call<void>(
    TAURI_COMMAND.REVEAL_CLIPBOARD_ITEM,
    "commands:labels.reveal",
    { id },
  );
};

/**
 * Saves an image history item as a PNG file; returns `null` without a success toast when the
 * user cancels.
 */
export const saveClipboardImageToFile = async (id: string) => {
  const path = await call<string | null>(
    TAURI_COMMAND.SAVE_CLIPBOARD_IMAGE_TO_FILE,
    "commands:labels.saveImage",
    { id },
  );

  if (path !== null) {
    getMessageApi().success(i18n.t("commands:messages.imageSaved"));
  }

  return path;
};

/**
 * Writes back to the clipboard (no simulated paste): the context menu's "copy".
 * `plain` is an explicit plain-text action; the default copy format is decided by Rust from the
 * settings and item kind.
 * On success it shows the "copied" toast; callers need nothing else.
 */
export const writeToClipboard = async (id: string, plain: boolean) => {
  await call<void>(TAURI_COMMAND.WRITE_TO_CLIPBOARD, "commands:labels.copy", {
    id,
    plain,
  });

  getMessageApi().success(i18n.t("commands:messages.copied"));
};

/**
 * "Write back + hide the shelf + simulate the system paste" in one command.
 * `plain` is an explicit plain-text / path paste; the default paste format is decided by Rust
 * from the settings and item kind.
 * Enter, number shortcuts and the context menu all use it.
 */
export const pasteClipboardItem = (id: string, plain: boolean) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEM,
    "commands:labels.paste",
    { id, plain },
  );
};

/**
 * Multi-select paste: pastes the items in the given order (text-only selections are joined with
 * newlines and pasted once).
 */
export const pasteClipboardItems = (ids: string[], plain: boolean) => {
  return call<void>(
    TAURI_COMMAND.PASTE_CLIPBOARD_ITEMS,
    "commands:labels.paste",
    { ids, plain },
  );
};

/**
 * Starts an OS-level drag-out: drags an item out of the shelf into other apps.
 *
 * - Files / Image: dragged as files, with the native OS icon as preview.
 * - Text (HTML / RTF too): the receiver picks its format; Rust draws a card from the first lines
 *   of text as preview (Windows; on macOS a PNG of the text, or the source app icon).
 *
 * macOS returns at once (the OS handles the drop async); Windows awaits until the drop.
 * Failures already got a toast in `call`; callers usually need nothing else.
 */
export const startDragClipboardItem = (id: string) => {
  return call<void>(
    TAURI_COMMAND.START_DRAG_CLIPBOARD_ITEM,
    "commands:labels.drag",
    { id },
  );
};

/**
 * Toggles favorite; `favorite` is the intended new state (for the toast text).
 * Rust returns the real state after the toggle, which callers use to update the UI.
 * On success a "favorited / unfavorited" toast; failures also say which ("favorite failed /
 * unfavorite failed").
 */
export const toggleClipboardItemFavorite = async (
  id: string,
  favorite: boolean,
  options?: QuietOption,
) => {
  const next = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_FAVORITE,
    favorite
      ? "commands:labels.toggleFavorite"
      : "commands:labels.cancelFavorite",
    { id },
  );

  if (!options?.quiet) {
    getMessageApi().success(
      i18n.t(
        next
          ? "commands:messages.favoriteAdded"
          : "commands:messages.favoriteRemoved",
      ),
    );
  }

  return next;
};

/**
 * Toggles pinned; `pinned` is the intended new state, for the failure toast text.
 * Rust returns the real state after the toggle, which callers use for the UI and list order.
 */
export const toggleClipboardItemPinned = async (
  id: string,
  pinned: boolean,
) => {
  const next = await call<boolean>(
    TAURI_COMMAND.TOGGLE_CLIPBOARD_ITEM_PINNED,
    pinned ? "commands:labels.pinItem" : "commands:labels.unpinItem",
    { id },
  );

  getMessageApi().success(
    i18n.t(
      next ? "commands:messages.itemPinned" : "commands:messages.itemUnpinned",
    ),
  );

  return next;
};

/**
 * Deletes an item; the command does **not** broadcast `clipboard://updated`, so callers remove
 * it locally from the result.
 * Ordinary, favorite and pinned items each read their own protection / confirmation switch.
 * On success a "deleted" toast.
 */
export const deleteClipboardItem = async (
  id: string,
  isFavorite: boolean,
  isPinned: boolean,
): Promise<boolean> => {
  const contentSettings = settingsState.clipboard?.content;

  if (isFavorite && !(contentSettings?.deleteFavoriteItems ?? false)) {
    return false;
  }

  if (isPinned && !(contentSettings?.deletePinnedItems ?? false)) {
    return false;
  }

  const needConfirm =
    (isFavorite && (contentSettings?.deleteFavoriteConfirm ?? true)) ||
    (isPinned && (contentSettings?.deletePinnedConfirm ?? true)) ||
    (!isFavorite && !isPinned && (contentSettings?.deleteConfirm ?? true));

  if (needConfirm) {
    const ok = await new Promise<boolean>((resolve) => {
      getModalApi().confirm({
        cancelText: i18n.t("common:actions.cancel"),
        centered: true,
        content: i18n.t("commands:deleteConfirm.content"),
        okButtonProps: { danger: true },
        okText: i18n.t("common:actions.delete"),
        onCancel: () => resolve(false),
        onOk: () => resolve(true),
        title: i18n.t("commands:deleteConfirm.title"),
      });
    });

    if (!ok) return false;
  }

  await call<void>(
    TAURI_COMMAND.DELETE_CLIPBOARD_ITEM,
    "commands:labels.delete",
    { id },
  );

  getMessageApi().success(
    i18n.t("commands:messages.deletedUndo", {
      shortcut: formatRecordedShortcut(UNDO_DELETE_KEYS),
    }),
  );

  return true;
};

/**
 * Restores the most recently deleted item (undo window kept by Rust). Rust broadcasts
 * `clipboard://updated` with `restored` so the list reloads and selects it.
 */
export const restoreDeletedClipboardItem = async () => {
  const restoredId = await call<string | null>(
    TAURI_COMMAND.RESTORE_DELETED_CLIPBOARD_ITEM,
    "commands:labels.restoreDeleted",
  );

  if (restoredId)
    getMessageApi().success(i18n.t("commands:messages.itemRestored"));

  return restoredId;
};

/**
 * Clears the history; favorites and pinned items stay by default, the confirmation decides
 * whether protected items go too.
 */
export const clearClipboardItems = async (): Promise<boolean> => {
  const options = await confirmClearClipboardItems();

  if (!options) return false;

  const removed = await call<number>(
    TAURI_COMMAND.CLEAR_CLIPBOARD_ITEMS,
    "commands:labels.clearClipboardItems",
    {
      deleteFavorites: options.deleteFavorites,
      deletePinned: options.deletePinned,
    },
  );

  getMessageApi().success(
    i18n.t("commands:messages.clipboardItemsCleared", { count: removed }),
  );

  return true;
};

/**
 * Updates the note; Rust trims it and turns an empty one into `null`, returning the normalized
 * `note` and `autoFavorited`.
 * Callers copy the returned `note` into their mirror, so typing only spaces cannot leave a
 * non-empty mirror over a NULL in the DB.
 * On success a toast: "saved and favorited" when auto-favorite fired, else "saved".
 */
/**
 * Full plain text of a text item for the editor (the list only has the summary).
 */
export const getClipboardItemText = (id: string) => {
  return call<string>(
    TAURI_COMMAND.GET_CLIPBOARD_ITEM_TEXT,
    "commands:labels.loadText",
    { id },
  );
};

/**
 * Saves edited text and returns the refreshed item.
 */
export const updateClipboardItemText = async (id: string, text: string) => {
  const item = await call<ClipboardItem | null>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_ITEM_TEXT,
    "commands:labels.saveText",
    { id, text },
  );

  getMessageApi().success(i18n.t("commands:messages.textSaved"));

  return item;
};

export const updateClipboardItemNote = async (
  id: string,
  note: string | null,
) => {
  const result = await call<UpdateNoteResult>(
    TAURI_COMMAND.UPDATE_CLIPBOARD_ITEM_NOTE,
    "commands:labels.saveNote",
    { id, note },
  );

  getMessageApi().success(
    i18n.t(
      result.autoFavorited
        ? "commands:messages.noteSavedAndFavorited"
        : "commands:messages.noteSaved",
    ),
  );

  return result;
};

/**
 * Shows a window by label (Preferences, the shelf, ...).
 */
export const showWindow = (label: string) => {
  return call<void>(TAURI_COMMAND.SHOW_WINDOW, "commands:labels.openWindow", {
    label,
  });
};

/**
 * Hides a window by label (Preferences, the shelf, ...).
 */
export const hideWindow = (label: string) => {
  return call<void>(TAURI_COMMAND.HIDE_WINDOW, "commands:labels.closeWindow", {
    label,
  });
};

/**
 * Reports that this WebView finished its basic setup; Rust's lifecycle manager moves the window
 * to ready.
 * No toast on failure: the ready handshake is an internal signal, only logged.
 */
export const notifyWindowReady = async (label: string) => {
  try {
    await invoke<void>(TAURI_COMMAND.NOTIFY_WINDOW_READY, { label });
  } catch (error) {
    log.error("notify window ready failed", toAppError(error));
  }
};

/**
 * Marks whether the window has an unsaved draft; while any owner is set Rust delays the idle
 * destroy.
 */
export const setWindowDirty = async (
  label: string,
  owner: string,
  dirty: boolean,
) => {
  try {
    await invoke<void>(TAURI_COMMAND.SET_WINDOW_DIRTY, {
      dirty,
      label,
      owner,
    });
  } catch (error) {
    log.error("set window dirty failed", toAppError(error));
  }
};

/**
 * Takes a short keep-alive lease on the window, so a native dialog or long task is not cut by the
 * idle destroy.
 */
export const acquireWindowKeepalive = async (
  label: string,
  owner: string,
  reason: string,
  timeoutMs?: number,
) => {
  try {
    await invoke<void>(TAURI_COMMAND.ACQUIRE_WINDOW_KEEPALIVE, {
      label,
      owner,
      reason,
      timeoutMs,
    });
  } catch (error) {
    log.error("acquire window keepalive failed", toAppError(error));
  }
};

/**
 * Releases a keep-alive lease.
 */
export const releaseWindowKeepalive = async (label: string, owner: string) => {
  try {
    await invoke<void>(TAURI_COMMAND.RELEASE_WINDOW_KEEPALIVE, {
      label,
      owner,
    });
  } catch (error) {
    log.error("release window keepalive failed", toAppError(error));
  }
};

/**
 * Reads the window lifecycle debug snapshot.
 */
export const getWindowLifecycleSnapshot = async () => {
  try {
    return await invoke<WindowLifecycleSnapshot[]>(
      TAURI_COMMAND.GET_WINDOW_LIFECYCLE_SNAPSHOT,
    );
  } catch (error) {
    log.error("get window lifecycle snapshot failed", toAppError(error));

    return [];
  }
};

/**
 * Shows or hides the macOS Dock / Windows taskbar icon.
 */
export const showTaskbarIcon = (visible: boolean) => {
  return call<void>(
    TAURI_COMMAND.SHOW_TASKBAR_ICON,
    "commands:labels.setTaskbarIcon",
    {
      visible,
    },
  );
};

/**
 * Sets the shelf's pinned state: applies in Rust at once (resign_key / outside-click auto-hide).
 */
export const setClipboardWindowPinned = (pinned: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_WINDOW_PINNED,
    "commands:labels.setClipboardWindowPinned",
    {
      pinned,
    },
  );
};

/**
 * Pauses the shelf's auto-hide for a while, so it stays visible during native dialogs such as a
 * file picker.
 */
export const setClipboardWindowAutoHideSuspended = (suspended: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_WINDOW_AUTO_HIDE_SUSPENDED,
    "commands:labels.setClipboardWindowAutoHideSuspended",
    {
      suspended,
    },
  );
};

/**
 * Windows shelf edit mode: focusable while an input is active, not focusable again when editing
 * ends.
 */
export const setClipboardWindowEditing = async (editing: boolean) => {
  try {
    await invoke<void>(TAURI_COMMAND.SET_CLIPBOARD_WINDOW_EDITING, {
      editing,
    });
  } catch (error) {
    log.error("set clipboard window editing failed", toAppError(error));
  }
};

/**
 * Opens or moves the system-level clipboard preview overlay.
 * `anchor` is the list item's rectangle in the shelf webview's client coordinates.
 */
export const showClipboardPreview = (
  itemId: string,
  anchor: PreviewAnchorRect,
) => {
  return call<ClipboardPreviewState | null>(
    TAURI_COMMAND.SHOW_CLIPBOARD_PREVIEW,
    "commands:labels.openPreview",
    { anchor, itemId },
  );
};

/**
 * Closes the system-level clipboard preview overlay.
 */
export const closeClipboardPreview = () => {
  return call<void>(
    TAURI_COMMAND.CLOSE_CLIPBOARD_PREVIEW,
    "commands:labels.closePreview",
  );
};

/**
 * The latest state, for the preview window's first render.
 */
export const getClipboardPreviewState = () => {
  return call<ClipboardPreviewState | null>(
    TAURI_COMMAND.GET_CLIPBOARD_PREVIEW_STATE,
    "commands:labels.loadPreviewState",
  );
};

/**
 * Reads the normalized payload the preview window's Content Viewer needs.
 */
export const getClipboardPreviewPayload = (itemId: string) => {
  return call<ClipboardPreviewPayload | null>(
    TAURI_COMMAND.GET_CLIPBOARD_PREVIEW_PAYLOAD,
    "commands:labels.loadPreviewContent",
    { itemId },
  );
};

/**
 * Plays the copy sound once, for the preview button in Preferences.
 */
export const playCopySound = () => {
  return call<void>(
    TAURI_COMMAND.PLAY_COPY_SOUND,
    "commands:labels.playCopySound",
  );
};

/**
 * Shows the item context menu at the cursor in the shelf (Rust owns the menu instance).
 *
 * After a click Rust emits `clipboard://menu-action` with `{action, itemId}`,
 * which `List.tsx` listens to once and dispatches to the existing handlers (toast / confirm
 * modal / local mirror sync).
 *
 * The menu lifecycle lives in Rust to avoid tauri-apps/tauri#9470: a frontend `Menu.new` that is
 * garbage-collected right after `popup` makes clicks crash / hang through muda on Windows.
 */
export const popupClipboardItemMenu = (
  itemId: string,
  availableActions: ClipboardAction[],
  currentGroupIds: string[],
  isFavorite: boolean,
  isPinned: boolean,
  hasNote: boolean,
) => {
  return call<void>(
    TAURI_COMMAND.POPUP_CLIPBOARD_ITEM_MENU,
    "commands:labels.openMenu",
    {
      input: {
        availableActions,
        currentGroupIds,
        hasNote,
        isFavorite,
        isPinned,
        itemId,
      },
    },
  );
};

/**
 * Reads the payload to render in the Windows custom context menu window.
 * Used for the first render after the window was destroyed and rebuilt; failures are only logged.
 */
export const getContextMenuPayload = async () => {
  try {
    return await invoke<ContextMenuShowPayload | null>(
      TAURI_COMMAND.GET_CONTEXT_MENU_PAYLOAD,
    );
  } catch (error) {
    log.error("get context menu payload failed", toAppError(error));

    return null;
  }
};

/**
 * Reads the payload to render in the Windows custom submenu window.
 * Used for the first render after the window was destroyed and rebuilt; failures are only logged.
 */
export const getContextSubmenuPayload = async () => {
  try {
    return await invoke<ShowContextSubmenuInput | null>(
      TAURI_COMMAND.GET_CONTEXT_SUBMENU_PAYLOAD,
    );
  } catch (error) {
    log.error("get context submenu payload failed", toAppError(error));

    return null;
  }
};

/**
 * Shows the Windows custom submenu window.
 * Internal menu lifecycle commands only log failures, so hovering never bothers the user.
 */
export const showContextSubmenu = async (input: ShowContextSubmenuInput) => {
  try {
    await invoke<void>(TAURI_COMMAND.SHOW_CONTEXT_SUBMENU, { input });
  } catch (error) {
    log.error("show context submenu failed", toAppError(error));
  }
};

/**
 * Hides the Windows custom submenu window.
 */
export const hideContextSubmenu = async () => {
  try {
    await invoke<void>(TAURI_COMMAND.HIDE_CONTEXT_SUBMENU);
  } catch (error) {
    log.error("hide context submenu failed", toAppError(error));
  }
};

/**
 * Hides the Windows custom main menu and submenu windows.
 */
export const hideContextMenus = async () => {
  try {
    await invoke<void>(TAURI_COMMAND.HIDE_CONTEXT_MENUS);
  } catch (error) {
    log.error("hide context menus failed", toAppError(error));
  }
};

/**
 * Type-to-search (Windows shelf): tells the keyboard hook whether the search query is
 * non-empty, so Space types a space instead of opening the preview.
 */
export const setClipboardSearchTyping = (active: boolean) => {
  return call<void>(
    TAURI_COMMAND.SET_CLIPBOARD_SEARCH_TYPING,
    "commands:labels.setClipboardSearchTyping",
    {
      active,
    },
  );
};
