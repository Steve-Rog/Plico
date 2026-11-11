import { proxy } from "valtio";
import { listAllApps } from "@/commands";
import type { ClipboardApp } from "@/types/clipboard";
import { log } from "@/utils/log";

interface SourceAppsState {
  apps: ClipboardApp[];
  loading: boolean;
}

export const sourceAppsState = proxy<SourceAppsState>({
  apps: [],
  loading: false,
});

let sourceAppsPreload: Promise<void> | null = null;
let sourceAppsLoaded = false;
let sourceAppsRequestToken = 0;

/**
 * Warms up the app filter data, so the Preferences list is filled as soon as the window is
 * created in the background.
 */
export function preloadSourceApps() {
  if (sourceAppsLoaded) return Promise.resolve();
  if (sourceAppsPreload) return sourceAppsPreload;

  sourceAppsPreload = runSourceAppsPreload();

  return sourceAppsPreload;
}

/**
 * Refreshes the full filterable app list in the background, keeping the real metadata of the
 * ignored apps on the right.
 */
export async function refreshSourceApps(preservedIds: string[]) {
  await replaceSourceApps(listAllApps(), "refresh source apps failed", {
    preservedIds,
  });
}

/**
 * Fetches the full filterable app list again, running apps and stored source apps.
 */
export async function reloadSourceApps() {
  await loadSourceApps();
}

/**
 * Merges one new app, so an app added by hand shows in both lists at once.
 */
export function mergeSourceApp(app: ClipboardApp) {
  const merged = new Map(
    sourceAppsState.apps.map((item) => {
      return [item.id, item];
    }),
  );
  merged.set(app.id, app);
  sourceAppsState.apps = Array.from(merged.values());
  sourceAppsLoaded = true;
}

/**
 * Removes deleted source apps from the Preferences global mirror.
 */
export function removeSourceApps(ids: string[]) {
  if (ids.length === 0) return;

  const removed = new Set(ids);
  sourceAppsState.apps = sourceAppsState.apps.filter((app) => {
    return !removed.has(app.id);
  });
}

/**
 * Fetches every known source app into the Preferences global mirror.
 */
async function loadSourceApps() {
  await replaceSourceApps(listAllApps(), "load source apps failed");
}

/**
 * Runs one shared warm-up request and releases the reused Promise when done.
 */
async function runSourceAppsPreload() {
  try {
    await loadSourceApps();
  } finally {
    sourceAppsPreload = null;
  }
}

/**
 * Writes the result of the latest source-app request, so a slower old request cannot overwrite a
 * newer refresh.
 */
async function replaceSourceApps(
  request: Promise<ClipboardApp[]>,
  errorMessage: string,
  options: { preservedIds?: string[] } = {},
) {
  const token = sourceAppsRequestToken + 1;
  sourceAppsRequestToken = token;
  sourceAppsState.loading = true;

  try {
    const apps = await request;
    if (sourceAppsRequestToken !== token) return;

    sourceAppsState.apps = mergePreservedApps(apps, options.preservedIds ?? []);
    sourceAppsLoaded = true;
  } catch (error) {
    if (sourceAppsRequestToken !== token) return;

    log.warn(errorMessage, error);
  } finally {
    if (sourceAppsRequestToken === token) {
      sourceAppsState.loading = false;
    }
  }
}

/**
 * Replaces the left list with the latest filterable apps, keeping the full rows of the ignored
 * apps.
 */
function mergePreservedApps(apps: ClipboardApp[], preservedIds: string[]) {
  if (preservedIds.length === 0) return apps;

  const merged = new Map(
    apps.map((app) => {
      return [app.id, app];
    }),
  );
  const preserved = new Set(preservedIds);

  for (const app of sourceAppsState.apps) {
    if (!preserved.has(app.id)) continue;
    if (merged.has(app.id)) continue;

    merged.set(app.id, app);
  }

  return Array.from(merged.values());
}
