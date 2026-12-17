import {
  offerRestartForLanguage,
  setAutostart,
  showTaskbarIcon,
} from "@/commands";
import { updateSettings } from "@/stores/settings";
import type { SettingsPatch } from "@/types/settings";
import type { PreferenceSetting, SettingValue } from "../types/preferences";

/**
 * Submits one setting change and runs the system side effects bound to that setting.
 */
export async function commitSettingChange(
  setting: PreferenceSetting,
  value: SettingValue,
) {
  if (!setting.path) return;

  await applySideEffects(setting, value);
  await updateSettings(buildPatch(setting.path, value));

  if (setting.id === "appearance.language") {
    await offerRestartForLanguage(String(value));
  }
}

/**
 * Whether a setting value really changed, so nothing is saved for nothing.
 */
export function settingValuesEqual(left: SettingValue, right: SettingValue) {
  if (Array.isArray(left) || Array.isArray(right)) {
    if (!Array.isArray(left) || !Array.isArray(right)) return false;
    if (left.length !== right.length) return false;

    return left.every((item, index) => {
      return item === right[index];
    });
  }

  if (typeof left === "object" || typeof right === "object") {
    if (typeof left !== "object" || typeof right !== "object") return false;
    if (left === null || right === null) return false;

    return JSON.stringify(left) === JSON.stringify(right);
  }

  return left === right;
}

/**
 * Turns a schema path and a control value into a deep patch Rust `update_settings` accepts.
 */
function buildPatch(
  path: readonly string[],
  value: SettingValue,
): SettingsPatch {
  const [head, ...rest] = path;
  if (!head) return {};

  return {
    [head]: buildNestedPatch(rest, value),
  } as SettingsPatch;
}

/**
 * Builds a nested patch recursively; array fields are replaced whole.
 */
function buildNestedPatch(
  path: readonly string[],
  value: SettingValue,
): SettingValue | Record<string, unknown> {
  const [head, ...rest] = path;
  if (!head) return value;

  return {
    [head]: buildNestedPatch(rest, value),
  };
}

/**
 * Runs the side effects of settings that must reach the system at once.
 */
async function applySideEffects(
  setting: PreferenceSetting,
  value: SettingValue,
) {
  if (setting.id === "control.autoStart") {
    await setAutostart(Boolean(value));
    return;
  }

  if (setting.id === "control.dockIcon") {
    await showTaskbarIcon(Boolean(value));
  }
}
