import { proxy } from "valtio";

interface ClipboardStatsState {
  /**
   * Total under the current List query filter. Written by `List` each time Rust returns a new
   * page;
   * `Footer` subscribes and shows "N items", without an IPC of its own.
   * `null` until loaded; the Footer then renders a placeholder (0 or nothing).
   */
  total: number | null;
}

/**
 * Shared list stats: List and Footer reuse the `total` that comes with the Rust list query.
 * Never merge it into `clipboardViewState`: that one is passed through with `...rest` as query
 * arguments.
 */
export const clipboardStatsState = proxy<ClipboardStatsState>({
  total: null,
});
