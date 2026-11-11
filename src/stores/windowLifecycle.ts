import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { proxy } from "valtio";

import { TAURI_EVENT } from "@/constants/events";
import { log } from "@/utils/log";

/**
 * Window lifecycle phase, matching Rust `LifecyclePhase` one to one (camelCase).
 */
export type LifecyclePhase =
  | "notCreated"
  | "created"
  | "ready"
  | "visible"
  | "hiddenWarm"
  | "dormant"
  | "destroyPending"
  | "destroyed";

/**
 * Payload of the Rust `window://lifecycle` event.
 */
interface LifecyclePayload {
  label: string;
  phase: LifecyclePhase;
  generation: number;
  reason: string;
  visible: boolean;
}

/**
 * Lifecycle mirror of the current WebView. The source of truth is in Rust
 * (`WindowLifecycleManager`).
 *
 * Each WebView only cares about its own window, so the subscription filters by `label`; other
 * windows' phases are not mirrored.
 * The initial `created` is a placeholder; Rust moves it forward on show / hide / ready events.
 */
export const windowLifecycleState = proxy<{
  phase: LifecyclePhase;
  visible: boolean;
  generation: number;
}>({
  generation: 0,
  phase: "created",
  visible: false,
});

const currentLabel = getCurrentWebviewWindow().label;

/**
 * One-time startup subscription to `window://lifecycle`, only for the current window's phase.
 * Runs on module import; a singleton within one WebView by nature.
 */
export const windowLifecycleReady: Promise<void> = (async () => {
  try {
    await listen<LifecyclePayload>(TAURI_EVENT.WINDOW_LIFECYCLE, (event) => {
      const { generation, label, phase, visible } = event.payload;

      if (label !== currentLabel) return;

      windowLifecycleState.generation = generation;
      windowLifecycleState.phase = phase;
      windowLifecycleState.visible = visible;
    });
  } catch (error) {
    log.error("Failed to listen window lifecycle event", error);
  }
})();
