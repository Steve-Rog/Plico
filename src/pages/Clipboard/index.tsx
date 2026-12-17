import { useClipboardWindowEditableFocus } from "@/hooks/useClipboardWindowEditableFocus";
import { cn } from "@/utils/cn";
import { isWin } from "@/utils/is";
import Group from "./components/Group";
import Header from "./components/Header";
import List from "./components/List";

const Clipboard = () => {
  useClipboardWindowEditableFocus();

  return (
    <div
      className={cn("shelf-panel flex size-screen flex-col overflow-hidden", {
        "rounded-4": !isWin,
        // Windows: the window itself is the rounded container (8px DWM corners), so the panel only
        // matches it instead of drawing a second frame inside.
        "shelf-panel-flush rounded-2": isWin,
      })}
      data-tauri-drag-region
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
