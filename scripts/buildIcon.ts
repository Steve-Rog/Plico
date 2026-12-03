import { execSync } from "node:child_process";
import { copyFileSync } from "node:fs";

/**
 * Generates `src-tauri/icons/` from the app logo, then replaces the Windows `.ico` and macOS
 * `.icns` with the hand-tuned ones from the Plico identity kit (better small sizes).
 */
(() => {
  execSync("tauri icon src-tauri/assets/logo.png", { stdio: "inherit" });

  copyFileSync(
    "branding/plico/icons/windows/plico.ico",
    "src-tauri/icons/icon.ico",
  );
  copyFileSync(
    "branding/plico/icons/macos/plico.icns",
    "src-tauri/icons/icon.icns",
  );
})();
