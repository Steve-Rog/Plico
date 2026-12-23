/**
 * Mocked Tauri for looking at Plico pages in a plain browser (`pnpm dev:vite`, then
 * `/scripts/qa/mock-tauri/?route=/&theme=dark&platform=macos`). Only for design reviews: no Rust,
 * no real data. Query params:
 * - `route`: hash route of the page (`/`, `/preference`, `/preview`, `/text-editor`, ...)
 * - `label`: window label (defaults from the route)
 * - `theme`: `light` | `dark`; `platform`: `macos` | `windows`; `lang`: `it-IT` | `en-US` | `zh-CN`
 * - `sort`: `createdAtDesc` | `updatedAtDesc` | `useCountDesc`.
 * - `empty=1`: no items (empty state); `slow=1`: items and preview payload arrive after 3 s.
 * - `adminPrompt=1`: Plico in a folder users can change, so "Run as administrator" asks UAC,
 *   with stale tasks left to remove.
 * - `confirm=0`: deleting an ordinary card asks no confirmation.
 * - `lan=off`: paired devices remain listed while sharing is off.
 * - `peers=none` | `unrecognized`: no paired device, or one that must be paired again.
 * - `copies=N`: the fixture cards repeated N times (fresh ids), for paging and scrolling.
 *
 * The list keeps state: delete, pin and favorite change it, and `window.__mockShelf` (`copy()`,
 * `receive()`, `restore()`, `show()`, `hide()`) plays a new copy, a text received from another
 * device (it glows once), an undo-delete and the shelf's visibility.
 * The Paste Stack keeps state too (remove, reverse, clear; `pasteNext()` pastes its first row);
 * `menu()` / `submenu()` show the context menus again, `preview(id, index)` points the preview at
 * the card `id` in slot `index` (`preview(null)` closes it).
 */
import type { InvokeArgs } from "@tauri-apps/api/core";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { CapturePause } from "@/commands/types";
import { TAURI_COMMAND } from "@/constants/commands";
import { TAURI_EVENT } from "@/constants/events";
import type { ClipboardItem, ClipboardItemQuery } from "@/types/clipboard";
import type { DeviceId, LanStatus, PairedDevice } from "@/types/lan";
import {
  CODE_FULL,
  GROUPS,
  HISTORY_APPS,
  ITEMS,
  LONG_TEXT_FULL,
  PREVIEW_IMAGE,
} from "./fixtures";
import SETTINGS from "./settings.json";

const params = new URLSearchParams(location.search);
const route = params.get("route") ?? "/";
const theme = params.get("theme") === "dark" ? "dark" : "light";
const platform = params.get("platform") ?? "macos";
const lang = params.get("lang") ?? "it-IT";
const empty = params.get("empty") === "1";
const adminPrompt = params.get("adminPrompt") === "1";
/** `groups=15`: that many pinboards (the fixtures, then numbered ones), to try the tab overflow. */
const groupCount = Number(params.get("groups") ?? GROUPS.length);
/** `listDelay=120`: list pages answer that many ms late, to try a view change under a slow answer. */
const listDelayMs = Number(params.get("listDelay") ?? 0);

const ROUTE_LABELS: Record<string, string> = {
  "/": "clipboard",
  "/context-menu": "context-menu",
  "/context-submenu": "context-submenu",
  "/onboarding": "onboarding",
  "/preference": "preference",
  "/preview": "clipboard-preview",
  "/text-editor": "text-editor",
  "/tray-panel": "tray-panel",
};
const label = params.get("label") ?? ROUTE_LABELS[route] ?? "clipboard";
const lanEnabled = params.get("lan") !== "off";
let lanStatus: LanStatus = {
  allowSensitive: false,
  available: true,
  deviceKind: platform === "windows" ? "pc" : "mac",
  deviceName: "This device",
  enabled: lanEnabled,
  listening: lanEnabled,
};
let lanPeers: PairedDevice[] = [
  {
    autoSend: false,
    deviceId: "a".repeat(64) as DeviceId,
    name: "Test Mac",
    online: true,
    pairedAt: "2026-01-01T10:00:00Z",
    receiveEnabled: true,
    recognized: true,
  },
  {
    autoSend: false,
    deviceId: "b".repeat(64) as DeviceId,
    name: "Test PC",
    online: false,
    pairedAt: "2026-01-02T10:00:00Z",
    receiveEnabled: true,
    recognized: true,
  },
];

if (params.get("peers") === "none") lanPeers = [];
if (params.get("peers") === "unrecognized") lanPeers[0].recognized = false;

const settings = structuredClone(SETTINGS) as typeof SETTINGS;

/** Applies a settings patch like Rust `update_settings`: objects merge, anything else replaces. */
function mergeSettings(target: object, patch: Record<string, unknown>) {
  const fields = target as Record<string, unknown>;

  for (const [key, value] of Object.entries(patch)) {
    const current = fields[key];
    if (isObject(current) && isObject(value)) {
      mergeSettings(current, value);
      continue;
    }

    fields[key] = value;
  }
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
settings.appearance.theme = theme;
settings.appearance.language = lang;
const sort = params.get("sort");
if (
  sort === "createdAtDesc" ||
  sort === "updatedAtDesc" ||
  sort === "useCountDesc"
)
  settings.clipboard.content.sort = sort;
if (params.get("confirm") === "0") {
  settings.clipboard.content.deleteConfirm = false;
}

const copies = Math.max(1, Number(params.get("copies") ?? 1));
const items: ClipboardItem[] = empty
  ? []
  : Array.from({ length: copies }, (_value, round) => {
      return ITEMS.map((item) => {
        return round === 0 ? item : { ...item, id: `${item.id}-${round}` };
      });
    }).flat();
/** Paste Stack examples in display order. */
const stackIds = [
  "received",
  "linkWithFavicon",
  "email",
  "folderPath",
  "date",
  "amount",
  "color",
  "code",
  "secret",
  "image",
  "long",
];
let pasteStack = stackIds.flatMap((id) => {
  return items.filter((item) => {
    return item.id === id;
  });
});
let previewRequest = 1;
/** The last deleted card and its index, for `__mockShelf.restore()`. */
let lastDeleted: { index: number; item: ClipboardItem } | null = null;
let copyCount = 0;
let capturePause: CapturePause = { paused: false, until: null };
let stackActive = false;

/**
 * Index of the card `id` in the mocked history, or -1.
 */
const indexOfItem = (id: unknown) => {
  return items.findIndex((item) => {
    return item.id === id;
  });
};

/**
 * One page of the mocked history in the selected order, with the favorites filter applied.
 */
const listPage = (query: ClipboardItemQuery | undefined) => {
  const list = query?.favorite
    ? items.filter((item) => {
        return item.isFavorite;
      })
    : [...items];
  const order = query?.copyOrder
    ? "createdAtDesc"
    : (query?.sort ?? settings.clipboard.content.sort);

  list.sort((a, b) => {
    const pinned = Number(b.isPinned) - Number(a.isPinned);
    if (!query?.copyOrder && pinned !== 0) return pinned;

    const byCopy = b.createdAt.localeCompare(a.createdAt);
    if (order === "createdAtDesc") return byCopy;
    if (order === "useCountDesc") return b.useCount - a.useCount || byCopy;

    return b.updatedAt.localeCompare(a.updatedAt) || byCopy;
  });

  const offset = query?.offset ?? 0;
  const limit = query?.limit ?? list.length;

  return {
    hasMore: offset + limit < list.length,
    list: list.slice(offset, offset + limit),
    total: list.length,
  };
};

(window as unknown as Record<string, unknown>).__mockShelf = {
  /** Adds a fresh copy at the top of the selected time order, below pinned cards. */
  copy: () => {
    copyCount += 1;
    const template = ITEMS[copyCount % ITEMS.length];
    const id = `copy-${copyCount}`;
    const copiedAt = new Date().toISOString();
    items.unshift({
      ...template,
      createdAt: copiedAt,
      displayCreatedAt: copiedAt.slice(11, 16),
      id,
      isPinned: false,
      updatedAt: copiedAt,
    });
    return emit("clipboard://updated", { id, kind: template.kind });
  },
  hide: () => {
    return emit("window://visibility", { label, visible: false });
  },
  menu: () => {
    return emit("context-menu://show", contextMenuPayload);
  },
  /** The first row of the stack is pasted and leaves it. */
  pasteNext: () => {
    pasteStack = pasteStack.slice(1);
    return emit("paste-stack://updated", null);
  },
  preview: (id: string | null, index = 0) => {
    if (id === null) return emit("preview://updated", null);

    previewRequest += 1;
    const left = 40 + index * 300;

    return emit("preview://updated", {
      ...previewState,
      itemId: id,
      layout: {
        ...previewState.layout,
        sourceRect: { ...previewState.layout.sourceRect, left },
      },
      requestId: previewRequest,
    });
  },
  /** Adds a text received just now from another device, the way a LAN delivery does. */
  receive: (name = "PC-Studio") => {
    copyCount += 1;
    const template = ITEMS.find((item) => {
      return item.kind === "text" && !item.subKind && !item.isSensitive;
    });
    if (!template) return;

    const id = `received-${copyCount}`;
    const copiedAt = new Date().toISOString();
    items.unshift({
      ...template,
      createdAt: copiedAt,
      displayCreatedAt: copiedAt.slice(11, 16),
      id,
      isPinned: false,
      note: null,
      sourceAppIconPath: void 0,
      sourceAppId: null,
      sourceAppName: void 0,
      sourceDeviceId: "cd".repeat(32),
      sourceDeviceName: name,
      updatedAt: copiedAt,
    });
    return emit("clipboard://updated", { id, kind: "text", received: true });
  },
  /** Undo of the last delete: the card goes back to its old place. */
  restore: () => {
    if (!lastDeleted) return;

    const { index, item } = lastDeleted;
    lastDeleted = null;
    items.splice(index, 0, item);
    return emit("clipboard://updated", { kind: item.kind, restored: item.id });
  },
  show: () => {
    return emit("window://visibility", { label, visible: true });
  },
  submenu: (action = "moveToGroup") => {
    return emit("context-submenu://show", submenuPayload(action));
  },
};

const groups = Array.from({ length: groupCount }, (_value, index) => {
  const fixture = GROUPS[index % GROUPS.length];
  if (index < GROUPS.length) return fixture;

  return {
    ...fixture,
    id: `pinboard-${index + 1}`,
    name: `Pinboard ${index + 1}`,
    sortOrder: index,
  };
});

const previewItemId = params.get("item") ?? "long";

const PREVIEW_TEXT: Record<string, string> = {
  code: CODE_FULL,
  long: LONG_TEXT_FULL,
};

/**
 * Builds the preview payload of a fixture item, as Rust would.
 */
const previewPayload = (id: string) => {
  const item = ITEMS.find((entry) => {
    return entry.id === id;
  });
  if (!item) return null;

  return {
    createdAt: item.createdAt,
    files: (item.fileEntries ?? []).map((entry) => {
      return { ...entry, size: 1_200_000 };
    }),
    id: item.id,
    imageExists: item.kind === "image",
    imageHeight: item.height,
    imagePath: item.kind === "image" ? PREVIEW_IMAGE : null,
    imageWidth: item.width,
    isSensitive: item.isSensitive,
    kind: item.kind,
    size: item.size,
    sourceDeviceName: item.sourceDeviceName,
    subKind: item.subKind,
    text: PREVIEW_TEXT[item.id] ?? item.summary ?? item.content,
    totalFiles: item.fileEntries?.length ?? 0,
    updatedAt: item.updatedAt,
  };
};

const W = window.innerWidth;
const H = window.innerHeight;

const previewState = {
  anchor: { height: 280, left: 40, top: H - 300, width: 284 },
  clipboardWindow: { height: 340, width: W, x: 0, y: H - 340 },
  itemId: previewItemId,
  layout: {
    overlayRect: { height: H, left: 0, top: 0, width: W },
    panelRect: { height: 360, left: 120, top: H - 760, width: 480 },
    placement: "top",
    sourceRect: { height: 284, left: 40, top: H - 310, width: 284 },
  },
  requestId: 1,
  scaleFactor: 2,
  sessionId: 1,
  workArea: { height: H, width: W, x: 0, y: 0 },
};

const contextMenuPayload = {
  groups: [
    [
      { accelerator: "Enter", action: "paste", label: "Incolla" },
      {
        accelerator: "Shift+Enter",
        action: "pasteAsPlainText",
        label: "Incolla come testo semplice",
      },
      { accelerator: "CmdOrCtrl+C", action: "copy", label: "Copia" },
    ],
    [
      {
        accelerator: "CmdOrCtrl+E",
        action: "editText",
        label: "Modifica testo",
      },
      { accelerator: null, action: "editNote", label: "Aggiungi nota" },
      {
        accelerator: "CmdOrCtrl+P",
        action: "togglePinned",
        label: "Fissa in alto",
      },
      {
        accelerator: null,
        action: "moveToGroup",
        groups: GROUPS.map((group) => {
          return {
            checked: group.id === "work",
            id: group.id,
            label: group.name,
          };
        }),
        label: "Aggiungi a pinboard",
      },
    ],
    [{ accelerator: "Backspace", action: "delete", label: "Elimina" }],
  ],
  isFavorite: false,
  isPinned: false,
  itemId: "long",
};

/**
 * The submenu of a context menu row with groups, as the root menu asks Rust to show it.
 */
const submenuPayload = (action: string) => {
  const row = contextMenuPayload.groups.flat().find((candidate) => {
    return candidate.action === action;
  });

  return {
    action,
    anchor: { height: 32, left: 4, top: 4, width: 240 },
    groups: row && "groups" in row ? row.groups : [],
    itemId: contextMenuPayload.itemId,
  };
};

/**
 * Returns the fixture answer of a Tauri command; unknown ones resolve to null and are logged.
 */
const handle = (cmd: string, args: Record<string, unknown> | undefined) => {
  switch (cmd) {
    case TAURI_COMMAND.LAN_STATUS:
      return lanStatus;
    case TAURI_COMMAND.LAN_LIST_PEERS:
      return lanPeers;
    case TAURI_COMMAND.LAN_SET_ENABLED: {
      const enabled = args?.enabled === true;
      lanStatus = { ...lanStatus, enabled, listening: enabled };
      return emit(TAURI_EVENT.LAN_STATUS, lanStatus);
    }
    case TAURI_COMMAND.LAN_SET_ALLOW_SENSITIVE:
      lanStatus = { ...lanStatus, allowSensitive: args?.allow === true };
      return emit(TAURI_EVENT.LAN_STATUS, lanStatus);
    case TAURI_COMMAND.LAN_SET_AUTO_SEND:
    case TAURI_COMMAND.LAN_SET_RECEIVE: {
      const field =
        cmd === TAURI_COMMAND.LAN_SET_AUTO_SEND ? "autoSend" : "receiveEnabled";
      lanPeers = lanPeers.map((peer) => {
        return peer.deviceId === args?.deviceId
          ? { ...peer, [field]: args.enabled === true }
          : peer;
      });
      return emit(TAURI_EVENT.LAN_PEERS, lanPeers);
    }
    case TAURI_COMMAND.LAN_REMOVE_PEER:
      lanPeers = lanPeers.filter((peer) => {
        return peer.deviceId !== args?.deviceId;
      });
      return emit(TAURI_EVENT.LAN_PEERS, lanPeers);
    case TAURI_COMMAND.LAN_RESET_TRUST:
      lanPeers = [];
      return emit(TAURI_EVENT.LAN_PEERS, lanPeers);
    case TAURI_COMMAND.LAN_PAIR_STATE:
    case TAURI_COMMAND.LAN_PAIR_CANCEL:
      return { state: "closed" };
    case TAURI_COMMAND.LAN_PAIR_OPEN:
      return {
        candidates: [],
        expiresAt: new Date(Date.now() + 120_000).toISOString(),
        state: "open",
      };
    case "get_settings":
    case "reset_settings":
      // A copy: the page keeps what it gets in its own store.
      return structuredClone(settings);
    case "update_settings":
      mergeSettings(settings, (args?.patch ?? {}) as Record<string, unknown>);
      void emit(TAURI_EVENT.SETTINGS_UPDATED, structuredClone(settings));
      return structuredClone(settings);
    case "list_clipboard_items":
      return listPage(args?.query as ClipboardItemQuery | undefined);
    case TAURI_COMMAND.LIST_CLIPBOARD_ITEM_IDS:
      return items.map((item) => {
        return item.id;
      });
    case "delete_clipboard_item": {
      const index = indexOfItem(args?.id);
      if (index < 0) return false;

      lastDeleted = { index, item: items[index] };
      items.splice(index, 1);
      return true;
    }
    case "toggle_clipboard_item_pinned": {
      const index = indexOfItem(args?.id);
      if (index < 0) return false;

      const [item] = items.splice(index, 1);
      const pinned = !item.isPinned;
      const pinnedCount = items.filter((entry) => {
        return entry.isPinned;
      }).length;
      items.splice(pinned ? 0 : pinnedCount, 0, { ...item, isPinned: pinned });
      return pinned;
    }
    case "toggle_clipboard_item_favorite": {
      const index = indexOfItem(args?.id);
      if (index < 0) return false;

      items[index] = { ...items[index], isFavorite: !items[index].isFavorite };
      return items[index].isFavorite;
    }
    case "plugin:window|is_visible":
      return true;
    case "list_clipboard_groups":
      return groups;
    case "list_history_apps":
    case "list_all_apps":
      return HISTORY_APPS;
    case "get_clipboard_preview_state":
      return route === "/preview" ? previewState : null;
    case "get_clipboard_preview_payload":
      return previewPayload(String(args?.itemId ?? previewItemId));
    case "get_text_editor_session":
      return { itemId: "long", richText: false, sessionId: 1 };
    case "get_clipboard_item_text": {
      const item = items[indexOfItem(args?.id)];

      return item?.subKind === "url" ? item.summary : LONG_TEXT_FULL;
    }
    case TAURI_COMMAND.LIST_CLIPBOARD_ITEM_FORMATS:
      return [
        { format: "singleLine", isLast: false, label: "Una riga" },
        { format: "uppercase", isLast: true, label: "MAIUSCOLO" },
        { format: "lowercase", isLast: false, label: "minuscolo" },
        { format: "codeBlock", isLast: false, label: "Blocco di codice" },
      ];
    case TAURI_COMMAND.PREVIEW_CLIPBOARD_ITEM_AS: {
      const item = items[indexOfItem(args?.id)];
      if (!item || (item.isSensitive && !args?.onPurpose))
        throw { kind: "Clipboard", message: "Mock: preview refused" };

      const summary = item.isSensitive
        ? "fake-secret-for-the-mock"
        : (item.summary ?? "");
      const converted: Record<string, string> = {
        codeBlock: `\`\`\`\n${summary}\n\`\`\``,
        lowercase: summary.toLowerCase(),
        singleLine: summary.replace(/\s+/g, " "),
        uppercase: summary.toUpperCase(),
      };

      return (converted[String(args?.format)] ?? summary).slice(0, 256);
    }
    case TAURI_COMMAND.READ_SENSITIVE_CLIPBOARD_ITEM: {
      const item = items[indexOfItem(args?.id)];
      if (item?.kind !== "text" || !item.isSensitive)
        throw { kind: "Clipboard", message: "Mock: not a sensitive text" };

      return "fake-secret-for-the-mock";
    }
    case "get_context_menu_payload":
      return contextMenuPayload;
    case "get_context_submenu_payload":
      return submenuPayload("moveToGroup");
    case "get_storage_usage":
      return {
        databaseBytes: 48_000_000,
        resourcesBytes: 310_000_000,
        settingsBytes: 4_000,
        totalBytes: 358_004_000,
      };
    // Always an update, so Preferences captures show the sidebar card.
    case "get_available_update":
      return {
        notes:
          "Update notice, faster shelf on large histories and fixes for pinboard items.",
        url: "https://github.com/Steve-Rog/Plico/releases/tag/v1.2.0",
        version: "1.2.0",
      };
    // Never resolves in the real app (Plico restarts); a no-op here.
    case "install_available_update":
      return null;
    case "get_update_progress":
      return null;
    case "get_paste_stack_status":
      return { active: stackActive, count: 0 };
    case TAURI_COMMAND.TOGGLE_PASTE_STACK:
      stackActive = !stackActive;
      return emit(TAURI_EVENT.PASTE_STACK_UPDATED, {
        active: stackActive,
        count: 0,
      });
    case TAURI_COMMAND.GET_CAPTURE_PAUSE:
      return capturePause;
    case TAURI_COMMAND.SET_CAPTURE_PAUSE: {
      const minutes = args?.length === "quarterHour" ? 15 : 60;
      const timed = args?.length && args.length !== "untilResumed";
      capturePause = {
        paused: Boolean(args?.length),
        until: timed
          ? new Date(Date.now() + minutes * 60_000).toISOString()
          : null,
      };
      return emit(TAURI_EVENT.CLIPBOARD_PAUSE, capturePause);
    }
    case "get_paste_stack":
      return { active: true, items: pasteStack };
    case "remove_from_paste_stack":
      pasteStack = pasteStack.filter((item) => {
        return item.id !== args?.id;
      });
      return emit("paste-stack://updated", null);
    case "reverse_paste_stack":
      pasteStack = [...pasteStack].reverse();
      return emit("paste-stack://updated", null);
    case "clear_paste_stack":
      pasteStack = [];
      return emit("paste-stack://updated", null);
    case "get_storage_location":
      return {
        currentPath: "~/Library/Application Support/app.plico/prod",
        defaultPath: "~/Library/Application Support/app.plico/prod",
        isCustom: false,
      };
    case "get_run_as_admin_status":
      return {
        configured: false,
        executableProtected: !adminPrompt,
        runningAsAdmin: false,
        staleTasks: adminPrompt,
        taskReady: false,
      };
    case "remove_stale_admin_tasks":
      return null;
    case "get_window_lifecycle_snapshot":
      return [];
    case "plugin:window|theme":
      return theme;
    case "plugin:os|locale":
      return lang;
    case "plugin:app|version":
      return "1.7.3";
    case "plugin:app|name":
      return "Plico";
    case "plugin:app|tauri_version":
      return "2.11.0";
    case "plugin:log|log":
    case "notify_window_ready":
    case "plugin:window|set_theme":
    case "ensure_image_thumbnail":
      return null;
    default:
      console.info("[mock-tauri] unhandled", cmd, args);
      return null;
  }
};

mockWindows(label);
/** Commands that wait with `slow=1`, to look at loading states. */
const SLOW_COMMANDS = new Set([
  "get_clipboard_preview_payload",
  "list_clipboard_items",
]);

/**
 * Answers like `handle`, three seconds late for the slow commands when `slow=1`.
 */
const handleMaybeSlow = async (cmd: string, payload?: InvokeArgs) => {
  // Plico commands only take named arguments; raw byte payloads are not mocked.
  const args =
    payload instanceof ArrayBuffer ||
    payload instanceof Uint8Array ||
    Array.isArray(payload)
      ? void 0
      : payload;

  if (listDelayMs > 0 && cmd === "list_clipboard_items") {
    await new Promise((resolve) => {
      setTimeout(resolve, listDelayMs);
    });
  }

  if (params.get("slow") === "1" && SLOW_COMMANDS.has(cmd)) {
    await new Promise((resolve) => {
      setTimeout(resolve, 3000);
    });
  }

  return handle(cmd, args);
};

mockIPC(handleMaybeSlow, { shouldMockEvents: true });

const internals = window as unknown as Record<string, Record<string, unknown>>;

internals.__TAURI_INTERNALS__.convertFileSrc = (path: string) => {
  return path;
};
internals.__TAURI_OS_PLUGIN_INTERNALS__ = {
  arch: "aarch64",
  eol: "\n",
  exe_extension: "",
  family: "unix",
  os_type: platform,
  platform,
  version: "26.0",
};

document.documentElement.dataset.mockWallpaper = params.get("wallpaper") ?? "1";
location.hash = `#${route}`;

await import("../../../src/main.tsx");
