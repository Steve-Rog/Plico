import { useState } from "react";
import { getPasteStackStatus } from "@/commands";
import { TAURI_EVENT } from "@/constants/events";
import type { PasteStackStatus } from "@/types/clipboard";
import { useTauriSnapshot } from "./useTauriSnapshot";

const IDLE_STATUS: PasteStackStatus = { active: false, count: 0 };

/**
 * Whether a Paste Stack runs and how many items it holds: read once, then followed through
 * `paste-stack://updated`.
 */
export const usePasteStackStatus = () => {
  const [status, setStatus] = useState<PasteStackStatus>(IDLE_STATUS);
  useTauriSnapshot(
    TAURI_EVENT.PASTE_STACK_UPDATED,
    getPasteStackStatus,
    setStatus,
  );

  return status;
};
