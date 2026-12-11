/**
 * Settings, launch at login, run as administrator, global shortcuts and external links.
 */

import { invoke } from "@tauri-apps/api/core";
import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import type { Settings, SettingsPatch } from "@/types/settings";
import { getMessageApi, getModalApi } from "@/utils/feedback";
import { isMac } from "@/utils/is";
import { log } from "@/utils/log";
import { call } from "./core";
import type { AdminLaunchStatus } from "./types";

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
 * Deletes the stale "Run as administrator" tasks after one UAC prompt; resolves when they are
 * gone (also when there was none), rejects when the prompt is declined or the delete fails.
 */
export const removeStaleAdminTasks = () => {
  return call<void>(
    TAURI_COMMAND.REMOVE_STALE_ADMIN_TASKS,
    "commands:labels.removeStaleAdminTasks",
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
