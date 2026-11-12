import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useMount } from "ahooks";
import type { FC } from "react";
import { Outlet, useRouteError } from "react-router";
import { notifyWindowReady } from "@/commands";
import { log } from "@/utils/log";

/**
 * Pathless parent of every window's page. The router renders it only once the matched page chunk
 * has loaded, so mounting here means the page is on screen: tell Rust the window is ready.
 * `notifyWindowReady` already swallows and logs failures.
 */
export const RootLayout: FC = () => {
  useMount(async () => {
    await notifyWindowReady(getCurrentWebviewWindow().label);
  });

  return <Outlet />;
};

/**
 * Shown while a lazy page chunk loads on a window's first render; the window stays blank, as it
 * already does while the settings load.
 */
export const RootHydrateFallback: FC = () => {
  return null;
};

/**
 * Render errors and failed chunk loads: logged instead of the router's default error screen.
 */
export const RootErrorBoundary: FC = () => {
  const error = useRouteError();

  log.error("route render failed", error instanceof Error ? error : { error });

  return null;
};
