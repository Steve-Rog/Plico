/**
 * Onboarding window and the EcoPaste import step.
 */

import { TAURI_COMMAND } from "@/constants/commands";
import i18n from "@/i18n";
import type { Settings } from "@/types/settings";
import { getMessageApi } from "@/utils/feedback";
import { call } from "./core";
import type {
  LegacyImportSelection,
  OnboardingLegacyDataDetection,
  OnboardingLegacyImportResult,
} from "./types";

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
