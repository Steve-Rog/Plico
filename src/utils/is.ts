import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { platform } from "@tauri-apps/plugin-os";
import { WINDOW_LABEL } from "@/constants/windows";

/**
 * Whether the app runs on macOS.
 */
export const isMac = platform() === "macos";

/**
 * Whether the app runs on Windows.
 */
export const isWin = platform() === "windows";

/**
 * Whether this is a Vite dev build (development mode). False in production builds.
 */
export const isDev = import.meta.env.DEV;

/**
 * Whether this is the shelf window on Windows (focusable=false, needs the low-level keyboard
 * hook).
 */
export const isWinClipboardWindow = () => {
  return isWin && getCurrentWebviewWindow().label === WINDOW_LABEL.CLIPBOARD;
};

/**
 * Whether a path / file name is a common image type (by extension, case-insensitive).
 */
export const isImage = (value: string) => {
  const regex =
    /\.(jpe?g|png|webp|avif|gif|svg|bmp|ico|tiff?|heic|heif|apng)$/i;

  return regex.test(value);
};
