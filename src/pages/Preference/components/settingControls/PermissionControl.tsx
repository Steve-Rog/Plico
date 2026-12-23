import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useMount } from "ahooks";
import { Button, Switch } from "antd";
import type { FC } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  checkAccessibilityPermission,
  checkFullDiskAccessPermission,
  requestAccessibilityPermission,
  requestFullDiskAccessPermission,
} from "tauri-plugin-macos-permissions-api";
import {
  getRunAsAdminStatus,
  removeStaleAdminTasks,
  restartAsAdmin,
  setRunAsAdmin,
} from "@/commands";
import CustomIconButton from "@/components/CustomIconButton";
import Tooltip from "@/components/Tooltip";
import { TAURI_EVENT } from "@/constants/events";
import { useTauriListen } from "@/hooks/useTauriListen";
import { getMessageApi, getModalApi } from "@/utils/feedback";
import { log } from "@/utils/log";
import type { PreferenceSetting } from "../../types/preferences";
import ControlFrame from "./ControlFrame";

const PERMISSION_POLL_INTERVAL_MS = 1_500;

type PermissionKind = NonNullable<
  Extract<PreferenceSetting["control"], { type: "permission" }>["kind"]
>;
type PermissionStatus = "granted" | "denied" | "unknown" | "notRequired";

interface PermissionState {
  configured: boolean;
  /** Windows asks through UAC at every elevated launch: Plico is in a folder users can change. */
  promptOnEveryLaunch: boolean;
  /** "Run as administrator" tasks are left that only an elevated delete (one UAC) removes. */
  staleTasks: boolean;
  status: PermissionStatus;
}

interface PermissionControlProps {
  disabled: boolean;
  setting: PreferenceSetting;
}

/**
 * Shows the system permission entry and refreshes the switch and status tag from the real
 * system state.
 */
const PermissionControl: FC<PermissionControlProps> = (props) => {
  const { t } = useTranslation(["preferences", "common"]);
  const { disabled, setting } = props;
  const [permissionState, setPermissionState] = useState<PermissionState>({
    configured: false,
    promptOnEveryLaunch: false,
    staleTasks: false,
    status: "unknown",
  });
  const [authorizing, setAuthorizing] = useState(false);
  const [windowVisible, setWindowVisible] = useState(true);
  const checkingRef = useRef(false);
  const isPermissionControl = setting.control.type === "permission";
  const kind = resolvePermissionKind(setting.control);

  const checkPermission = useCallback(async () => {
    if (!isPermissionControl) return;
    if (checkingRef.current) return;

    checkingRef.current = true;

    try {
      setPermissionState(await readPermissionState(kind));
    } catch (error) {
      log.warn("check preference permission failed", error);
    } finally {
      checkingRef.current = false;
    }
  }, [isPermissionControl, kind]);

  /**
   * Deletes the stale administrator tasks (Windows asks through UAC) and confirms it; the
   * command shows the error toast when the prompt is declined.
   */
  const removeStaleTasksAndNotify = async () => {
    await removeStaleAdminTasks();
    getMessageApi().success(
      t("schema.settings.permissions.adminStaleTasks.removed"),
    );
  };

  const handleRemoveStaleTasks = async () => {
    setAuthorizing(true);

    try {
      await removeStaleTasksAndNotify();
    } catch (error) {
      log.warn("remove stale administrator tasks failed", error);
    } finally {
      setAuthorizing(false);
      await checkPermission();
    }
  };

  const disableAdminLaunch = async () => {
    setAuthorizing(true);

    try {
      await setRunAsAdmin(false);
    } catch (error) {
      log.warn("disable administrator launch failed", error);
      setAuthorizing(false);
      await checkPermission();
      return;
    }

    try {
      // Not elevated, Plico cannot delete the tasks itself: one UAC prompt does it now.
      const status = await getRunAsAdminStatus();

      if (status.staleTasks) {
        await removeStaleTasksAndNotify();
      }
    } catch (error) {
      log.warn(
        "remove stale administrator tasks after disabling failed",
        error,
      );
    } finally {
      setAuthorizing(false);
      await checkPermission();
    }
  };

  const enableAdminLaunch = () => {
    getModalApi().confirm({
      cancelText: t("common:actions.cancel"),
      centered: true,
      content: t("schema.settings.permissions.adminRestartConfirm.content"),
      okText: t("schema.settings.permissions.adminRestartConfirm.ok"),
      onOk: async () => {
        setAuthorizing(true);

        try {
          await setRunAsAdmin(true);
          await restartAsAdmin();
        } catch (error) {
          log.warn("enable administrator launch failed", error);
        } finally {
          setAuthorizing(false);
          await checkPermission();
        }
      },
      title: t("schema.settings.permissions.adminRestartConfirm.title"),
    });
  };

  const handleChange = async (checked: boolean) => {
    if (kind === "runAsAdministrator") {
      if (checked) {
        enableAdminLaunch();
        return;
      }

      await disableAdminLaunch();
      return;
    }

    if (!checked) return;

    setAuthorizing(true);

    try {
      await requestSystemPermission(kind);
    } catch (error) {
      log.warn("request preference permission failed", error);
    } finally {
      setAuthorizing(false);
      await checkPermission();
    }
  };

  useMount(() => {
    void checkPermission();
  });

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, ({ payload }) => {
    if (payload.label !== getCurrentWebviewWindow().label) return;

    setWindowVisible(payload.visible);
    if (payload.visible) void checkPermission();
  });

  // Hidden windows stay loaded, so they must not keep asking the system.
  // The administrator state changes only by a restart or by this control's own actions, which
  // refresh it; polling would also race the refresh after removing the stale tasks.
  useEffect(() => {
    if (!isPermissionControl) return;
    if (kind === "runAsAdministrator") return;
    if (permissionState.status === "granted") return;
    if (!windowVisible) return;

    const timer = window.setInterval(() => {
      void checkPermission();
    }, PERMISSION_POLL_INTERVAL_MS);

    return () => {
      window.clearInterval(timer);
    };
  }, [
    checkPermission,
    isPermissionControl,
    kind,
    permissionState.status,
    windowVisible,
  ]);

  if (!isPermissionControl) return null;

  const checked =
    kind === "runAsAdministrator"
      ? permissionState.configured
      : permissionState.status === "granted";
  const loading = authorizing || permissionState.status === "unknown";

  return (
    <ControlFrame>
      <div className="flex items-center gap-2">
        {permissionState.staleTasks ? (
          <Tooltip
            title={t("schema.settings.permissions.adminStaleTasks.note")}
            trigger={["hover", "focus"]}
          >
            <Button
              danger
              disabled={disabled || loading}
              icon={<i aria-hidden="true" className="i-lucide:trash-2" />}
              onClick={handleRemoveStaleTasks}
              size="small"
            >
              {t("schema.settings.permissions.adminStaleTasks.remove")}
            </Button>
          </Tooltip>
        ) : null}
        {permissionState.promptOnEveryLaunch ? (
          <Tooltip
            title={t("schema.settings.permissions.adminPromptNote")}
            trigger={["hover", "focus", "click"]}
          >
            <CustomIconButton
              aria-label={t("schema.settings.permissions.adminPromptNote")}
              icon={
                <i
                  aria-hidden="true"
                  className="i-lucide:circle-alert text-ant-warning"
                />
              }
              size="small"
              type="text"
            />
          </Tooltip>
        ) : null}
        <Switch
          aria-label={t(`schema.settings.${setting.id}.title`)}
          checked={checked}
          disabled={disabled || loading}
          loading={loading}
          onChange={handleChange}
        />
      </div>
    </ControlFrame>
  );
};

export default PermissionControl;

function resolvePermissionKind(
  control: PreferenceSetting["control"],
): PermissionKind {
  if (control.type !== "permission") return "accessibility";

  return control.kind;
}

async function readPermissionState(
  kind: PermissionKind,
): Promise<PermissionState> {
  if (kind === "runAsAdministrator") {
    const status = await getRunAsAdminStatus();

    return {
      configured: status.configured,
      promptOnEveryLaunch: !status.executableProtected,
      staleTasks: status.staleTasks,
      status: status.runningAsAdmin ? "granted" : "denied",
    };
  }

  if (kind === "accessibility") {
    const granted = await checkAccessibilityPermission();

    return {
      configured: false,
      promptOnEveryLaunch: false,
      staleTasks: false,
      status: granted ? "granted" : "denied",
    };
  }

  if (kind === "fullDiskAccess") {
    const granted = await checkFullDiskAccessPermission();

    return {
      configured: false,
      promptOnEveryLaunch: false,
      staleTasks: false,
      status: granted ? "granted" : "denied",
    };
  }

  return {
    configured: false,
    promptOnEveryLaunch: false,
    staleTasks: false,
    status: "notRequired",
  };
}

async function requestSystemPermission(kind: PermissionKind): Promise<void> {
  if (kind === "accessibility") {
    await requestAccessibilityPermission();
    return;
  }

  if (kind === "fullDiskAccess") {
    await requestFullDiskAccessPermission();
  }
}
