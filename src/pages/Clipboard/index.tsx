import { useRef } from "react";
import { useSnapshot } from "valtio";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardWindowEditableFocus } from "@/hooks/useClipboardWindowEditableFocus";
import { useTauriListen } from "@/hooks/useTauriListen";
import { settingsState } from "@/stores/settings";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import Footer from "./components/Footer";
import Group from "./components/Group";
import Header from "./components/Header";
import List from "./components/List";
import { useShelfMotion } from "./hooks/useShelfMotion";

interface WindowVisibilityPayload {
  label: string;
  visible: boolean;
}

const Clipboard = () => {
  useClipboardWindowEditableFocus();

  const settings = useSnapshot(settingsState);
  const isShelf = settings.clipboard.window.position === "bottom";
  const panelRef = useRef<HTMLDivElement>(null);
  // Windows: the acrylic belongs to the window, so the window would have to move, not the page.
  const shelfMotion = useShelfMotion(panelRef, !isWin);

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    (event) => {
      const { label, visible } = event.payload;
      if (label !== WINDOW_LABEL.CLIPBOARD) return;

      if (visible) {
        shelfMotion.open();
      } else {
        shelfMotion.close();
      }
    },
  );

  if (isShelf) {
    return (
      <div
        className={cn("shelf-panel flex size-screen flex-col overflow-hidden", {
          "rounded-4": !isWin,
          // Windows: the window itself is the rounded container (8px DWM corners), so the panel only
          // matches it instead of drawing a second frame inside.
          "shelf-panel-flush rounded-2": isWin,
        })}
        data-tauri-drag-region
        // Separate keys: the vertical list must not reuse the panel node and its hidden frame.
        key="shelf"
        ref={panelRef}
      >
        <div
          className="flex shrink-0 items-center gap-3 px-5 pt-3 pb-1"
          data-tauri-drag-region
        >
          <Header />

          <Group />
        </div>

        <List />
      </div>
    );
  }

  return (
    <div
      className="flex size-screen flex-col overflow-hidden bg-ant-container"
      data-tauri-drag-region
      key="list"
    >
      <Header />

      <Group />

      <List />

      <Footer />
    </div>
  );
};

export default Clipboard;
