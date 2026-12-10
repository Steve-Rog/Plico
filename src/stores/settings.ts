import { listen } from "@tauri-apps/api/event";
import { proxy } from "valtio";

import {
  getSettings,
  resetSettings as invokeResetSettings,
  updateSettings as invokeUpdateSettings,
} from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import type { TauriEventPayloads } from "@/types/events";
import type { Settings, SettingsPatch } from "@/types/settings";

/**
 * Local mirror of the settings; the source of truth is in Rust (`SettingsStore`).
 *
 * The data flow is **strictly one-way**:
 *   component → `updateSettings(patch)` → Rust saves → Rust `emit("settings://updated")`
 *   → `listen` in every window → `Object.assign(settingsState, payload)` → components re-render
 *
 * So `updateSettings` does not change `settingsState` itself: the caller also gets it through
 * the event, so
 * every window's mirror always equals Rust's latest snapshot, with no drift from local optimistic
 * updates.
 *
 * The literal initial value is only a placeholder; components suspend on `use(settingsReady)`
 * until the first snapshot is in.
 */
export const settingsState = proxy<Settings>({} as Settings);

/**
 * One-time startup: subscribe to the Rust broadcast + fetch the first snapshot.
 * Runs on module import; React's `use(settingsReady)` waits for it inside Suspense.
 * Each webview loads this module once, so the subscription is a singleton by nature.
 */
export const settingsReady: Promise<void> = (async () => {
  await listen<TauriEventPayloads[typeof TAURI_EVENT.SETTINGS_UPDATED]>(
    TAURI_EVENT.SETTINGS_UPDATED,
    (event) => {
      Object.assign(settingsState, event.payload);
    },
  );

  const initial = await getSettings();

  Object.assign(settingsState, initial);
})();

/**
 * Sends a settings patch; the mirror is not updated here, it waits for Rust's
 * `settings://updated` broadcast through listen.
 * The returned snapshot is only for callers that need the result at once (e.g. a check before
 * closing a form).
 */
export async function updateSettings(patch: SettingsPatch): Promise<Settings> {
  return invokeUpdateSettings(patch);
}

/**
 * Resets every setting to its default; the mirror still waits for Rust's broadcast.
 */
export async function resetSettings(): Promise<Settings> {
  return invokeResetSettings();
}
