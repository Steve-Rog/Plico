import { open } from "@tauri-apps/plugin-dialog";
import type { TFunction } from "i18next";
import { addClipboardAppFromPath } from "@/commands";
import { mergeSourceApp } from "@/stores/sourceApps";
import { isMac } from "@/utils/is";

export const LOCAL_APP_PLATFORM = isMac ? "macos" : "windows";

/**
 * Resolves the selected app bundle or executable in Rust and adds it to the shared picker.
 */
export async function pickSourceApp(t: TFunction<"preferences">) {
  const selected = await open({
    directory: false,
    filters: [
      {
        extensions: [isMac ? "app" : "exe"],
        name: t("schema.settings.source.appTransfer.appFileFilter"),
      },
    ],
    multiple: false,
    title: t("schema.settings.source.appTransfer.addApp"),
  });
  if (!selected) return null;

  const app = await addClipboardAppFromPath(selected);
  mergeSourceApp(app);

  return app;
}
