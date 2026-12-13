/**
 * Shared invoke wrapper of the command modules: logs, shows the error toast and rethrows.
 */

import { invoke } from "@tauri-apps/api/core";
import i18n from "@/i18n";
import { getMessageApi } from "@/utils/feedback";
import { log } from "@/utils/log";

/**
 * Shape of the serialized Rust `AppError`: `kind` to branch on the variant, `message` for the
 * user, and `code` for a `Lan` problem (a `LanProblem` value).
 */
export interface AppError {
  kind: string;
  message: string;
  code?: string;
}

/**
 * Normalizes whatever an invoke rejects with into an `AppError` the frontend can show.
 */
export const toAppError = (error: unknown): AppError => {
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
export const call = async <T>(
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
