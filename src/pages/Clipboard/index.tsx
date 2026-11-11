import { useRef } from "react";
import { useSnapshot } from "valtio";
import { TAURI_EVENT } from "@/constants/events";
import { WINDOW_LABEL } from "@/constants/windows";
import { useClipboardWindowEditableFocus } from "@/hooks/useClipboardWindowEditableFocus";
import { useTauriListen } from "@/hooks/useTauriListen";
import { settingsState } from "@/stores/settings";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import { prefersReducedMotion } from "@/utils/motion";
import { SPRING_EASING } from "@/utils/spring";
import Footer from "./components/Footer";
import Group from "./components/Group";
import Header from "./components/Header";
import List from "./components/List";

/** How long the cards of a just-opened shelf take to enter; matches `.shelf-entering` in global.scss. */
const ENTER_MS = 900;

interface WindowVisibilityPayload {
  label: string;
  visible: boolean;
}

const Clipboard = () => {
  useClipboardWindowEditableFocus();

  const settings = useSnapshot(settingsState);
  const isShelf = settings.clipboard.window.position === "bottom";
  const panelRef = useRef<HTMLDivElement>(null);
  const enteringTimerRef = useRef<number | undefined>(void 0);

  useTauriListen<WindowVisibilityPayload>(
    TAURI_EVENT.WINDOW_VISIBILITY,
    (event) => {
      const { label, visible } = event.payload;
      if (label !== WINDOW_LABEL.CLIPBOARD || !visible) return;

      const panel = panelRef.current;
      if (!panel || prefersReducedMotion()) return;

      // Entrance: the panel rises from the bottom edge on a light spring, and the cards appear one
      // after another (`.shelf-entering`, global.scss).
      panel.animate(
        [
          { opacity: 0.4, transform: "translateY(100%)" },
          { opacity: 1, transform: "translateY(0)" },
        ],
        { duration: 460, easing: SPRING_EASING },
      );

      window.clearTimeout(enteringTimerRef.current);
      panel.classList.add("shelf-entering");
      enteringTimerRef.current = window.setTimeout(() => {
        panel.classList.remove("shelf-entering");
      }, ENTER_MS);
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
    >
      <Header />

      <Group />

      <List />

      <Footer />
    </div>
  );
};

export default Clipboard;
