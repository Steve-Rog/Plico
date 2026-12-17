import { useRef } from "react";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardWindowEditableFocus } from "@/hooks/useClipboardWindowEditableFocus";
import { useTauriListen } from "@/hooks/useTauriListen";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import Group from "./components/Group";
import Header from "./components/Header";
import List from "./components/List";
import { useShelfMotion } from "./hooks/useShelfMotion";

const Clipboard = () => {
  useClipboardWindowEditableFocus();

  const panelRef = useRef<HTMLDivElement>(null);
  // The window moves, not the page (macOS); where it does not, the cards enter instead.
  const shelfMotion = useShelfMotion(panelRef, isWin);

  useTauriListen(TAURI_EVENT.WINDOW_VISIBILITY, (event) => {
    const { label, visible } = event.payload;
    if (label !== WINDOW_LABEL.CLIPBOARD) return;

    if (visible) {
      shelfMotion.open();
    } else {
      shelfMotion.close();
    }
  });

  return (
    <div
      className={cn("shelf-panel flex size-screen flex-col overflow-hidden", {
        "rounded-4": !isWin,
        // Windows: the window itself is the rounded container (8px DWM corners), so the panel only
        // matches it instead of drawing a second frame inside.
        "shelf-panel-flush rounded-2": isWin,
      })}
      data-tauri-drag-region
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
};

export default Clipboard;
