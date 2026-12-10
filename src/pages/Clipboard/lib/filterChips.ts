import { clearViewFilter, clipboardViewState } from "@/stores/clipboardView";

/**
 * Removes the last chip of the search field, in reverse display order: date first, then app,
 * then type. Returns false when no chip was set, so callers can let Backspace fall through.
 */
export function removeLastFilterChip() {
  if (clipboardViewState.dateFilter !== null) {
    clearViewFilter("dateFilter");

    return true;
  }

  if (clipboardViewState.appFilter !== null) {
    clearViewFilter("appFilter");

    return true;
  }

  if (clipboardViewState.category !== null) {
    clearViewFilter("category");

    return true;
  }

  return false;
}
