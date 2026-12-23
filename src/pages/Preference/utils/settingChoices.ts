import type { AutoPaste, Retention } from "@/types/settings";
import type { PreferencePreset } from "../types/preferences";

const DAYS_PER_UNIT = { days: 1, months: 30, weeks: 7 } as const;

export type ClickGesture = "single" | "double";
export type ClickAction = "paste" | "copy" | "nothing";

/**
 * A retention as days, 0 = keep forever; a month is 30 days, as in the Rust cleanup. Hours round
 * up, so a saved value is never shown shorter than it is.
 */
export function retentionToDays(retention: Retention): number {
  const { unit, value } = retention;
  if (unit === "forever" || value <= 0) return 0;
  if (unit === "hours") return Math.ceil(value / 24);

  return value * DAYS_PER_UNIT[unit];
}

/** The retention saved for a number of days. */
export function daysToRetention(days: number): Retention {
  if (days <= 0) return { unit: "forever", value: 0 };

  return { unit: "days", value: days };
}

/** The ready-made choice with this amount, if any. */
export function findPreset(presets: PreferencePreset[], amount: number) {
  return presets.find((preset) => {
    return preset.amount === amount;
  });
}

/** Splits the saved left-click behavior into its two questions: which click, and what it does. */
export function splitClickAction(value: AutoPaste): {
  action: ClickAction;
  gesture: ClickGesture;
} {
  switch (value) {
    case "singleClickPaste":
      return { action: "paste", gesture: "single" };
    case "singleClickCopy":
      return { action: "copy", gesture: "single" };
    case "doubleClickCopy":
      return { action: "copy", gesture: "double" };
    case "doubleClickPaste":
      return { action: "paste", gesture: "double" };
    default:
      return { action: "nothing", gesture: "double" };
  }
}

/** The saved value for a click and its action; "nothing" is the same for both clicks. */
export function joinClickAction(
  gesture: ClickGesture,
  action: ClickAction,
): AutoPaste {
  if (action === "nothing") return "disabled";
  if (gesture === "single") {
    return action === "paste" ? "singleClickPaste" : "singleClickCopy";
  }

  return action === "paste" ? "doubleClickPaste" : "doubleClickCopy";
}
