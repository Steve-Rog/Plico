import type {
  AvailableUpdate,
  BackupReceivedPayload,
  CapturePause,
  ClipboardPreviewState,
  ContextMenuShowPayload,
  ShowContextSubmenuInput,
  TextEditorSession,
  UpdateProgress,
} from "@/commands/types";
import type { TAURI_EVENT } from "@/constants/events";
import type {
  ClipboardAction,
  ClipboardItem,
  ClipboardUpdatedPayload,
  PasteStackStatus,
} from "./clipboard";
import type { LanStatus, PairedDevice, PairingState, SendDevice } from "./lan";
import type { Settings } from "./settings";

/** Pointer position during a card drag, in client pixels. */
export interface DragPoint {
  x: number;
  y: number;
  inside: boolean;
}

export interface DragEndedPayload extends DragPoint {
  itemId: string;
}

interface MenuKeyPayload {
  key: string;
  shiftKey?: boolean;
}

interface NavEventPayload extends MenuKeyPayload {
  code?: string;
  type: "keydown" | "keyup";
  altKey?: boolean;
  ctrlKey?: boolean;
  repeat?: boolean;
  text?: string;
}

interface WindowVisibilityPayload {
  label: string;
  /** The window is parked until the shelf acknowledges this opening view. */
  openingId?: number;
  visible: boolean;
}

/** Payloads shared by event producers and subscribers at the Tauri boundary. */
export interface TauriEventPayloads {
  [TAURI_EVENT.BACKUP_RECEIVED]: BackupReceivedPayload;
  [TAURI_EVENT.CLIPBOARD_GROUPS_UPDATED]: null;
  [TAURI_EVENT.CLIPBOARD_MENU_ACTION]: {
    action: ClipboardAction;
    /** The recipient of `sendTo`; null from the native menu's other rows. */
    device?: SendDevice | null;
    groupId?: string;
    itemId: string;
  };
  [TAURI_EVENT.CLIPBOARD_OCR_UPDATED]: {
    availableActions: ClipboardAction[];
    id: string;
  };
  [TAURI_EVENT.CLIPBOARD_PAUSE]: CapturePause;
  [TAURI_EVENT.CLIPBOARD_TEXT_EDITED]: ClipboardItem;
  [TAURI_EVENT.CLIPBOARD_UPDATED]: ClipboardUpdatedPayload;
  [TAURI_EVENT.CONTEXT_MENU_SHOW]: ContextMenuShowPayload;
  [TAURI_EVENT.CONTEXT_SUBMENU_KEY]: MenuKeyPayload;
  [TAURI_EVENT.CONTEXT_SUBMENU_SHOW]: ShowContextSubmenuInput;
  [TAURI_EVENT.DRAG_OUT_ENDED]: DragEndedPayload;
  [TAURI_EVENT.DRAG_OUT_MOVED]: DragPoint;
  [TAURI_EVENT.KEYBOARD_MENU_NAV]: MenuKeyPayload;
  [TAURI_EVENT.KEYBOARD_NAV]: NavEventPayload;
  [TAURI_EVENT.LAN_PAIRING]: PairingState;
  [TAURI_EVENT.LAN_PEERS]: PairedDevice[];
  [TAURI_EVENT.LAN_STATUS]: LanStatus;
  [TAURI_EVENT.LINK_PREVIEW_UPDATED]: { urlHash: string };
  [TAURI_EVENT.PASTE_STACK_UPDATED]: PasteStackStatus;
  [TAURI_EVENT.PREFERENCE_HIGHLIGHT_SETTING]: { settingId: string };
  [TAURI_EVENT.PREVIEW_UPDATED]: ClipboardPreviewState | null;
  [TAURI_EVENT.SETTINGS_UPDATED]: Settings;
  [TAURI_EVENT.SHORTCUT_CONFLICT]: {
    action: string;
    binding: string;
    reason: string;
  };
  [TAURI_EVENT.TEXT_EDITOR_SESSION]: TextEditorSession | null;
  [TAURI_EVENT.UPDATE_AVAILABLE]: AvailableUpdate | null;
  [TAURI_EVENT.UPDATE_PROGRESS]: UpdateProgress | null;
  [TAURI_EVENT.WINDOW_BEFORE_DESTROY]: { label: string };
  [TAURI_EVENT.WINDOW_VISIBILITY]: WindowVisibilityPayload;
}

export type TauriEventPayload<K extends keyof TauriEventPayloads> =
  TauriEventPayloads[K];
