import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { open } from "@tauri-apps/plugin-dialog";
import { Button, Modal, Space, Tooltip } from "antd";
import type { FC } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  acquireWindowKeepalive,
  type ChangeStorageLocationResult,
  type CleanCacheResult,
  changeStorageLocation,
  checkForUpdate,
  cleanResourceCache,
  type ExportHistoryBackupResult,
  getWindowLifecycleSnapshot,
  inspectHistoryBackup,
  listClipboardGroups,
  openExternalUrl,
  openOnboarding,
  openPreferenceDirectory,
  releaseWindowKeepalive,
  resetStorageLocation,
  type StorageLocation,
  type WindowLifecycleSnapshot,
} from "@/commands";
import CustomIconButton from "@/components/CustomIconButton";
import { BACKUP_EXTENSION, LEGACY_BACKUP_EXTENSION } from "@/constants/backup";
import { GITHUB_URL, getWebsiteUrl } from "@/constants/urls";
import { resetSettings } from "@/stores/settings";
import type { ClipboardGroupRecord } from "@/types/clipboard";
import { getModalApi } from "@/utils/feedback";
import { log } from "@/utils/log";
import type { PreferenceSetting } from "../../types/preferences";
import { translatePreferenceControlLabel } from "../../utils/preferenceI18n";
import BackupExportModal from "../BackupExportModal";
import ClipboardGroupManagerModal from "../ClipboardGroupManagerModal";
import ControlFrame from "./ControlFrame";
import WindowLifecycleSnapshotTable from "./WindowLifecycleSnapshotTable";

const ABOUT_GITHUB_SETTING_ID = "about.github";
const ABOUT_WEBSITE_SETTING_ID = "about.website";
const CHECK_NOW_SETTING_ID = "control.checkNow";
const CLEAN_CACHE_SETTING_ID = "localData.cleanCache";
const CUSTOM_GROUPS_SETTING_ID = "organizing.customGroups";
const DATA_DIRECTORY_SETTING_ID = "localData.dataDirectory";
const EXPORT_BACKUP_SETTING_ID = "backup.exportHistory";
const IMPORT_BACKUP_SETTING_ID = "backup.importHistory";
const LOG_DIRECTORY_SETTING_ID = "localData.logDirectory";
const REOPEN_ONBOARDING_SETTING_ID = "control.reopenOnboarding";
const RESET_PREFERENCES_SETTING_ID = "diagnostics.resetPreferences";
const WINDOW_LIFECYCLE_SETTING_ID = "diagnostics.windowLifecycle";
type ActionResult =
  | ChangeStorageLocationResult
  | CleanCacheResult
  | ExportHistoryBackupResult;

interface ActionOptions {
  showLoading?: boolean;
  onError?: (error: unknown) => void;
}

interface ActionControlProps {
  disabled: boolean;
  setting: PreferenceSetting;
  onActionComplete?: (
    setting: PreferenceSetting,
    result?: ActionResult,
  ) => void;
  storageLocation: StorageLocation | null;
}

/**
 * Shows the action button on the right; every action control has the same size.
 */
const ActionControl: FC<ActionControlProps> = (props) => {
  const { t, i18n } = useTranslation(["preferences", "common"]);
  const { disabled, setting, storageLocation, onActionComplete } = props;
  const [loading, setLoading] = useState(false);
  const [exportModalOpen, setExportModalOpen] = useState(false);
  const [groupManagerOpen, setGroupManagerOpen] = useState(false);
  const [groupManagerGroups, setGroupManagerGroups] = useState<
    ClipboardGroupRecord[]
  >([]);
  const [lifecycleModalOpen, setLifecycleModalOpen] = useState(false);
  const [lifecycleSnapshot, setLifecycleSnapshot] = useState<
    WindowLifecycleSnapshot[]
  >([]);
  const windowLabel = getCurrentWebviewWindow().label;

  if (setting.control.type !== "action") return null;

  /**
   * Keeps the window alive while an action runs; after hiding, the idle destroy waits for the
   * lease to be released or to time out.
   */
  async function runWithKeepalive<T extends Promise<unknown>>(
    reason: string,
    task: () => T,
  ) {
    const owner = `action:${setting.id}`;

    await acquireWindowKeepalive(windowLabel, owner, reason, 120_000);
    try {
      return await task();
    } finally {
      await releaseWindowKeepalive(windowLabel, owner);
    }
  }

  const markActionComplete = (result?: ActionResult) => {
    onActionComplete?.(setting, result);
  };

  /**
   * Handles loading and completion for an action. A null reason lets a multi-step action
   * acquire its own leases and a false result skips completion after a cancellation or modal.
   */
  async function runAction(
    reason: string | null,
    work: () => Promise<ActionResult | false> | Promise<void>,
    options: ActionOptions = {},
  ) {
    const { showLoading = true, onError } = options;
    if (showLoading) setLoading(true);

    try {
      const result = await (reason ? runWithKeepalive(reason, work) : work());
      if (result !== false) markActionComplete(result || void 0);
    } catch (error) {
      if (!onError) throw error;

      onError(error);
    } finally {
      if (showLoading) setLoading(false);
    }
  }

  const ignoreReportedError = () => {
    // The command wrapper already reported the reason.
  };

  const cleanCache = () => {
    return runAction("clean-cache", cleanResourceCache);
  };

  const resetPreferenceSettings = () => {
    return runAction("reset-preferences", async () => {
      await resetSettings();
    });
  };

  const changeDataDirectory = () => {
    return runAction(
      null,
      async () => {
        const selected = await runWithKeepalive("change-data-directory", () => {
          return open({
            directory: true,
            multiple: false,
            title: t("preferences:storageLocation.pickTitle"),
          });
        });
        if (!selected || Array.isArray(selected)) return false;

        return runWithKeepalive("change-data-directory", () => {
          return changeStorageLocation(selected);
        });
      },
      { onError: ignoreReportedError },
    );
  };

  /** Lets the confirm modal close on failure after the command wrapper shows its toast. */
  const resetDataDirectory = () => {
    return runAction("reset-data-directory", resetStorageLocation, {
      onError: ignoreReportedError,
    });
  };

  const confirmCleanCache = () => {
    getModalApi().confirm({
      cancelText: t("common:actions.cancel"),
      centered: true,
      content: t(
        "preferences:schema.settings.localData.cleanCache.confirmContent",
      ),
      okText: t(
        "preferences:schema.settings.localData.cleanCache.controlLabel",
      ),
      onOk: cleanCache,
      title: t("preferences:schema.settings.localData.cleanCache.confirmTitle"),
    });
  };

  const confirmResetPreferences = () => {
    getModalApi().confirm({
      cancelText: t("common:actions.cancel"),
      centered: true,
      content: t(
        "preferences:schema.settings.diagnostics.resetPreferences.confirmContent",
      ),
      okButtonProps: { danger: true },
      okText: t("common:actions.reset"),
      onOk: resetPreferenceSettings,
      title: t(
        "preferences:schema.settings.diagnostics.resetPreferences.confirmTitle",
      ),
    });
  };

  const confirmResetDataDirectory = () => {
    getModalApi().confirm({
      cancelText: t("common:actions.cancel"),
      centered: true,
      content: t("preferences:storageLocation.resetConfirmContent"),
      okText: t("preferences:storageLocation.reset"),
      onOk: resetDataDirectory,
      title: t("preferences:storageLocation.resetConfirmTitle"),
    });
  };

  const openExportModal = () => {
    setExportModalOpen(true);
  };

  const openGroupManager = () => {
    return runAction(null, async () => {
      const groups = await runWithKeepalive(
        "open-group-manager",
        listClipboardGroups,
      );
      setGroupManagerGroups(groups);
      setGroupManagerOpen(true);
      return false;
    });
  };

  const checkNow = () => {
    return runAction(
      "check-for-update",
      async () => {
        await checkForUpdate();
      },
      { onError: ignoreReportedError },
    );
  };

  const openWindowLifecycleDiagnostics = () => {
    return runAction(null, async () => {
      const snapshot = await getWindowLifecycleSnapshot();
      setLifecycleSnapshot(snapshot);
      setLifecycleModalOpen(true);
      return false;
    });
  };

  /** Picks a backup and lets Rust inspect it and emit the event that opens the import dialog. */
  const pickImportBackup = () => {
    return runAction(
      null,
      async () => {
        const selected = await runWithKeepalive("pick-import-backup", () => {
          return open({
            directory: false,
            filters: [
              {
                extensions: [BACKUP_EXTENSION, LEGACY_BACKUP_EXTENSION],
                name: t("preferences:backup.fileFilter"),
              },
            ],
            multiple: false,
            title: t("preferences:backup.import.pickTitle"),
          });
        });
        if (!selected || Array.isArray(selected)) return false;

        await runWithKeepalive("inspect-import-backup", () => {
          return inspectHistoryBackup({ path: selected, source: "openFile" });
        });
        return false;
      },
      {
        onError: (error) => {
          log.warn("pick backup import file failed", error);
        },
      },
    );
  };

  const closeExportModal = () => {
    setExportModalOpen(false);
  };

  const closeGroupManager = () => {
    setGroupManagerOpen(false);
  };

  const closeLifecycleModal = () => {
    setLifecycleModalOpen(false);
  };

  const handleBackupExported = (result: ExportHistoryBackupResult) => {
    setExportModalOpen(false);
    markActionComplete(result);
  };

  const handleGroupManagerSaved = () => {
    setGroupManagerOpen(false);
    markActionComplete();
  };

  const handlers: Partial<Record<string, () => void | Promise<void>>> = {
    [ABOUT_GITHUB_SETTING_ID]: () => {
      return runAction(
        "open-github",
        () => {
          return openExternalUrl(GITHUB_URL);
        },
        { showLoading: false },
      );
    },
    [ABOUT_WEBSITE_SETTING_ID]: () => {
      return runAction(
        "open-website",
        () => {
          return openExternalUrl(getWebsiteUrl(i18n.language));
        },
        { showLoading: false },
      );
    },
    [CHECK_NOW_SETTING_ID]: checkNow,
    [CLEAN_CACHE_SETTING_ID]: confirmCleanCache,
    [CUSTOM_GROUPS_SETTING_ID]: openGroupManager,
    [EXPORT_BACKUP_SETTING_ID]: openExportModal,
    [IMPORT_BACKUP_SETTING_ID]: pickImportBackup,
    [LOG_DIRECTORY_SETTING_ID]: () => {
      return runAction(
        "open-log-directory",
        () => {
          return openPreferenceDirectory("logs");
        },
        { showLoading: false },
      );
    },
    [REOPEN_ONBOARDING_SETTING_ID]: () => {
      return runAction("reopen-onboarding", openOnboarding, {
        showLoading: false,
      });
    },
    [RESET_PREFERENCES_SETTING_ID]: confirmResetPreferences,
    [WINDOW_LIFECYCLE_SETTING_ID]: openWindowLifecycleDiagnostics,
  };

  const handleClick = async () => {
    await handlers[setting.id]?.();
  };

  const openDataDirectory = () => {
    return runAction("open-data-directory", () => {
      return openPreferenceDirectory("data");
    });
  };

  if (setting.id === DATA_DIRECTORY_SETTING_ID) {
    const canReset = storageLocation?.isCustom === true;

    return (
      <ControlFrame>
        <Space.Compact>
          <Tooltip title={t("preferences:storageLocation.open")}>
            <CustomIconButton
              aria-label={t("preferences:storageLocation.open")}
              disabled={disabled || loading}
              icon={<i aria-hidden="true" className="i-lucide:folder-open" />}
              loading={loading}
              onClick={openDataDirectory}
              type="default"
            />
          </Tooltip>

          <Tooltip title={t("preferences:storageLocation.change")}>
            <CustomIconButton
              aria-label={t("preferences:storageLocation.change")}
              disabled={disabled || loading}
              icon={<i aria-hidden="true" className="i-lucide:folder-sync" />}
              loading={loading}
              onClick={changeDataDirectory}
              type="default"
            />
          </Tooltip>

          <Tooltip title={t("preferences:storageLocation.reset")}>
            <CustomIconButton
              aria-label={t("preferences:storageLocation.reset")}
              disabled={disabled || loading || !canReset}
              icon={<i aria-hidden="true" className="i-lucide:rotate-ccw" />}
              loading={loading}
              onClick={confirmResetDataDirectory}
              type="default"
            />
          </Tooltip>
        </Space.Compact>
      </ControlFrame>
    );
  }

  return (
    <>
      <ControlFrame>
        <Button
          danger={setting.control.danger}
          disabled={disabled || loading}
          loading={loading}
          onClick={handleClick}
        >
          {translatePreferenceControlLabel(t, setting)}
        </Button>
      </ControlFrame>

      {setting.id === EXPORT_BACKUP_SETTING_ID ? (
        <BackupExportModal
          onCancel={closeExportModal}
          onExported={handleBackupExported}
          open={exportModalOpen}
        />
      ) : null}

      {setting.id === CUSTOM_GROUPS_SETTING_ID ? (
        <ClipboardGroupManagerModal
          groups={groupManagerGroups}
          onCancel={closeGroupManager}
          onSaved={handleGroupManagerSaved}
          open={groupManagerOpen}
        />
      ) : null}

      {setting.id === WINDOW_LIFECYCLE_SETTING_ID ? (
        <Modal
          footer={null}
          onCancel={closeLifecycleModal}
          open={lifecycleModalOpen}
          title={t(
            "preferences:schema.settings.diagnostics.windowLifecycle.modalTitle",
          )}
        >
          <WindowLifecycleSnapshotTable rows={lifecycleSnapshot} />
        </Modal>
      ) : null}
    </>
  );
};

export default ActionControl;
