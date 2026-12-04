import { useEffect } from "react";
import { registerShelfDialog } from "@/stores/shelfDialog";

/**
 * Marks a dialog as open over the shelf while `open` is true, so the shelf keyboard stands aside
 * (see `shelfDialogState`).
 */
export const useShelfDialog = (open: boolean) => {
  useEffect(() => {
    if (!open) return;

    return registerShelfDialog();
  }, [open]);
};
