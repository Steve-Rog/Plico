/**
 * Single entry point for frontend logging.
 *
 * - Always goes through `tauri-plugin-log` to Rust, into the LogDir file + Stdout, like Rust's
 *   `log::error!`.
 * - In dev also to the browser console (Rust's Webview target is dev-only too, so nothing flows
 *   back into the production webview).
 * - plugin-log's IPC is a Promise; callers need not await it, but it is caught so a failed log
 *   never becomes an unhandled rejection.
 */

import {
  debug as pluginDebug,
  error as pluginError,
  info as pluginInfo,
  warn as pluginWarn,
} from "@tauri-apps/plugin-log";

import { isDev } from "./is";

type Payload = unknown;
type Level = "debug" | "info" | "warn" | "error";

/**
 * Serializes the message + optional payload into one line, easy to search in the file.
 */
function format(message: string, payload?: Payload): string {
  if (payload === void 0) return message;

  if (payload instanceof Error) {
    return `${message}: ${payload.stack ?? payload.message}`;
  }

  try {
    return `${message}: ${JSON.stringify(payload)}`;
  } catch {
    return `${message}: ${String(payload)}`;
  }
}

/**
 * In dev the log also goes to the browser console, handy while debugging;
 * skipped in production, no pointless IO (the file log is plugin-log's job).
 */
function devConsole(level: Level, message: string, payload?: Payload): void {
  if (!isDev) return;

  const args: unknown[] = payload === void 0 ? [message] : [message, payload];

  // biome-ignore lint/suspicious/noConsole: dev-only console mirror for log channel
  console[level](...args);
}

async function safe(
  fn: (msg: string) => Promise<void>,
  msg: string,
): Promise<void> {
  try {
    await fn(msg);
  } catch {
    // At startup the IPC channel may not be ready yet; fall back to the console, no unhandled
    // rejection.
    // biome-ignore lint/suspicious/noConsole: log channel fallback
    console.error("[log fallback]", msg);
  }
}

export const log = {
  debug: (message: string, payload?: Payload) => {
    devConsole("debug", message, payload);
    safe(pluginDebug, format(message, payload));
  },
  error: (message: string, payload?: Payload) => {
    devConsole("error", message, payload);
    safe(pluginError, format(message, payload));
  },
  info: (message: string, payload?: Payload) => {
    devConsole("info", message, payload);
    safe(pluginInfo, format(message, payload));
  },
  warn: (message: string, payload?: Payload) => {
    devConsole("warn", message, payload);
    safe(pluginWarn, format(message, payload));
  },
};
