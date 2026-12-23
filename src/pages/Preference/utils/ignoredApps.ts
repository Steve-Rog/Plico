import type { ClipboardApp } from "@/types/clipboard";

export interface AppOption {
  iconPath: string | null;
  /** The app name, or its id when the app is unknown. */
  label: string;
  /** Bundle id or executable path. */
  value: string;
}

/** The known apps by name, each once. */
export function toAppOptions(apps: ReadonlyArray<ClipboardApp>): AppOption[] {
  const options = new Map(
    apps.map((app) => {
      return [
        app.id,
        { iconPath: app.iconPath, label: app.name, value: app.id },
      ];
    }),
  );

  return Array.from(options.values()).sort(compareApps);
}

/**
 * The ignored apps by name. An id without a known app (not running, never copied from) still
 * stops captures, so it is listed too: hiding it would hide what Plico ignores.
 */
export function ignoredAppOptions(
  ids: readonly string[],
  apps: readonly AppOption[],
): AppOption[] {
  return ids
    .map((id) => {
      const known = apps.find((app) => {
        return app.value === id;
      });

      return known ?? { iconPath: null, label: id, value: id };
    })
    .sort(compareApps);
}

function compareApps(left: AppOption, right: AppOption) {
  return left.label
    .toLocaleLowerCase()
    .localeCompare(right.label.toLocaleLowerCase());
}
