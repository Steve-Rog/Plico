/**
 * Matches Rust `db::models::ClipboardItem` (`serde(rename_all = "camelCase")`).
 * In the list view Rust empties `content` / `searchText` of text items; rendering uses
 * `summary`.
 */

export type ClipboardKind = "text" | "image" | "files";

export type ClipboardSubKind =
  | "rtf"
  | "html"
  | "url"
  | "email"
  | "color"
  | "path";

export type ClipboardPlatform = "macos" | "windows";

/**
 * Available context-menu actions. Matches Rust `ClipboardMenuAction` (`serde(rename_all =
 * "camelCase")`).
 * The backend gives the order; the frontend renders in that order.
 */
export type ClipboardAction =
  | "paste"
  | "pasteAsPlainText"
  | "pasteAsPath"
  | "pasteAs"
  | "pasteAsMarkdown"
  | "pasteAsMarkdownLink"
  | "pasteAsCodeBlock"
  | "pasteAsInlineCode"
  | "pasteAsRichText"
  | "pasteAsJsonPretty"
  | "pasteAsJsonCompact"
  | "pasteAsColoredCode"
  | "pasteAsSqlFormatted"
  | "pasteAsXmlIndented"
  | "pasteAsWithoutPrompts"
  | "pasteAsCleanLink"
  | "pasteAsImageText"
  | "pasteAsSingleLine"
  | "pasteAsCleanText"
  | "pasteAsUppercase"
  | "pasteAsLowercase"
  | "pasteAsCapitalized"
  | "copy"
  | "copyText"
  | "saveImage"
  | "openLink"
  | "openTicket"
  | "sendEmail"
  | "revealInFinder"
  | "revealInExplorer"
  | "toggleFavorite"
  | "togglePinned"
  | "showInHistory"
  | "sendTo"
  | "addDevice"
  | "moveToGroup"
  | "editText"
  | "editImage"
  | "addToPasteStack"
  | "editNote"
  | "delete";

/**
 * A form an item can be pasted as ("Paste as…"). Matches Rust `PasteFormat`.
 */
export type PasteFormat =
  | "markdown"
  | "richText"
  | "markdownLink"
  | "codeBlock"
  | "inlineCode"
  | "jsonPretty"
  | "jsonCompact"
  | "coloredCode"
  | "sqlFormatted"
  | "xmlIndented"
  | "withoutPrompts"
  | "cleanLink"
  | "imageText"
  | "singleLine"
  | "cleanText"
  | "uppercase"
  | "lowercase"
  | "capitalized";

/**
 * A form one card can turn to, with its name in the app language. Matches Rust
 * `PasteFormatChoice`.
 */
export interface PasteFormatChoice {
  format: PasteFormat;
  /** The format pasted with last in this session. */
  isLast: boolean;
  label: string;
}

export interface LinkPreview {
  title: string | null;
  siteName: string | null;
  imagePath: string | null;
  iconPath: string | null;
}

export interface ClipboardItem {
  id: string;
  kind: ClipboardKind;
  subKind: ClipboardSubKind | null;
  groupId: string | null;
  /** Comma-separated ids of the pinboards the item belongs to (an item can be in several). */
  groupIds?: string;
  sourceAppId: string | null;
  sourceDeviceId: string | null;
  /** Display name of the LAN device when the card was received. */
  sourceDeviceName: string | null;
  content: string;
  contentHash: string;
  searchText: string | null;
  summary: string | null;
  fileTypes: string | null;
  size: number | null;
  width: number | null;
  height: number | null;
  useCount: number;
  isFavorite: boolean;
  isPinned: boolean;
  isSensitive: boolean;
  platform: ClipboardPlatform;
  note: string | null;
  createdAt: string;
  updatedAt: string;
  /**
   * Source-app metadata returned with the backend's LEFT JOIN on `clipboard_apps`.
   * `sourceAppIconPath` is already an absolute path, resolved by the Rust commands with
   * `AppIconStore`;
   * the frontend renders `convertFileSrc(sourceAppIconPath)` directly.
   * `sourceAppIconFile` is the raw file name Rust uses internally; the frontend rarely needs it.
   */
  sourceAppName?: string;
  sourceAppIconFile?: string;
  sourceAppIconPath?: string;
  /**
   * Thumbnail absolute path of an image item, or of the one image file of a files item with
   * `filesPreviewKind = imagePreview` (prepared by the backend). Missing while the thumbnail is
   * not made yet: the list asks for it with `ensureImageThumbnail`. The original file's path is
   * never sent: a file Rust cannot thumbnail keeps its file icon.
   */
  imageThumbnailPath?: string;
  /** Prepared entries of a files item (same order as the paths in content, cut by Rust to the
   * configured count). */
  fileEntries?: FileEntry[];
  /** Available context-menu actions; Rust gives the order, the frontend renders it and looks up
   * labels / shortcuts by action. */
  availableActions?: ClipboardAction[];
  /** For sub_kind = color, the CSS color checked by Rust (only present when valid). */
  colorPreview?: string;
  /** How a files card renders, computed by the Rust commands from `fileEntries`. */
  filesPreviewKind?: "imagePreview" | "list";
  /** createdAt formatted by Rust in the local time zone, three ways: HH:mm / MM-DD HH:mm /
   * YYYY-MM-DD HH:mm. */
  displayCreatedAt?: string;
  /** Preview of a copied link, when one was fetched (Rust `LinkPreviewView`). */
  linkPreview?: LinkPreview;
  /** Name of the programming language of copied code ("Rust"), when Rust knows it. */
  codeLanguageName?: string;
  /** The summary as colored code, one HTML line each (`<span class="hl-…">`, sanitized before
   * rendering). */
  codeLines?: string[];
}

export interface ClipboardApp {
  id: string;
  ruleMatchKey: string;
  name: string;
  iconFile: string | null;
  iconPath: string | null;
  platform: ClipboardPlatform;
  createdAt: string;
  updatedAt: string;
}

export interface FileEntry {
  path: string;
  name: string;
  isDir: boolean;
  isImage: boolean;
  exists: boolean;
  iconPath?: string;
}

export type ClipboardItemSort =
  | "createdAtDesc"
  | "updatedAtDesc"
  | "useCountDesc";

export type ClipboardGroup = "all" | "text" | "image" | "files" | "favorite";

export type ClipboardRange = "all" | "favorite";

/**
 * Content type chip in the search bar; mirrors Rust `ClipboardTypeFilter`. Links and colors are
 * their own types, so `text` means text that is neither.
 */
export type ClipboardTypeFilter = "text" | "link" | "image" | "files" | "color";

export type PinboardRuleItemType = "any" | ClipboardTypeFilter;

/** Matches the Rust PinboardRuleInput command payload. */
export interface PinboardRuleInput {
  appKey: string;
  /** Omit when editing conditions to preserve the saved activation state. */
  enabled?: boolean;
  groupId: string;
  itemType: PinboardRuleItemType;
  platform: ClipboardPlatform;
}

export interface PinboardRule extends PinboardRuleInput {
  enabled: boolean;
  ruleMatchKey: string;
  id: string;
  createdAt: string;
  updatedAt: string;
}

export type ClipboardCategory = ClipboardTypeFilter;

/**
 * Date chip in the search bar: items copied in that local period; mirrors Rust
 * `ClipboardDateFilter`.
 */
export type ClipboardDateFilter =
  | "today"
  | "yesterday"
  | "last7Days"
  | "last30Days";

export type ClipboardGroupIcon = string;

export interface ClipboardGroupRecord {
  id: string;
  name: string;
  icon: ClipboardGroupIcon;
  /** Pinboard tab color `#rrggbb`, or null. */
  color: string | null;
  isHidden: boolean;
  sortOrder: number;
  createdAt: string;
  updatedAt: string;
}

export interface ClipboardGroupInput {
  name: string;
  icon: ClipboardGroupIcon;
  color: string | null;
  isHidden: boolean;
}

export interface ClipboardItemQuery {
  kind?: ClipboardKind;
  groupId?: string;
  favorite?: boolean;
  pinned?: boolean;
  /** Top list tab; Rust turns it into kind / favorite, the frontend maps nothing. */
  group?: ClipboardGroup;
  /** Content type chip; wins over `kind` on the Rust side. */
  typeFilter?: ClipboardTypeFilter;
  /** Date chip; filters by copy time (`createdAt`) in the user's local days. */
  dateFilter?: ClipboardDateFilter;
  keyword?: string;
  sort?: ClipboardItemSort;
  copyOrder?: boolean;
  limit?: number;
  offset?: number;
}

/**
 * One page of a list query; Rust gives `total` and `hasMore` directly,
 * so the frontend needs no `length === pageSize` guess.
 */
export interface ClipboardItemPage {
  list: ClipboardItem[];
  total: number;
  hasMore: boolean;
}

export interface HistoryItemLocation {
  id: string;
  index: number;
  offset: number;
  page: ClipboardItemPage;
}

/**
 * Note update result: the note normalized by Rust + whether auto-favorite fired.
 */
export interface UpdateNoteResult {
  note: string | null;
  autoFavorited: boolean;
}

/**
 * Matches Rust `paste_stack::PasteStackStatus`.
 */
export interface PasteStackStatus {
  active: boolean;
  count: number;
}

/**
 * Matches Rust `paste_stack::PasteStackView`: the items in paste order, decorated like cards.
 */
export interface PasteStackView {
  active: boolean;
  items: ClipboardItem[];
}

/**
 * Payload of `clipboard://updated`, mirror of Rust `clipboard::updated::ClipboardUpdated`.
 * Absent fields are left out of the JSON.
 */
export interface ClipboardUpdatedPayload {
  /** History changed after a LAN receive. */
  received?: boolean;
  /** Items removed by a cleanup: the scheduled one, or the user's clear when `cleared` is set. */
  cleanup?: number;
  /** The user cleared the history (not the scheduled cleanup): the list goes back to the start. */
  cleared?: boolean;
  /** The copy matched an existing item, which moved to the top. */
  deduplicated?: boolean;
  /** Pinboards affected by a live copy. Omitted when its membership is unknown. */
  groupIds?: string[];
  /** The item copied or reused. */
  id?: string;
  /** The history was replaced or merged (backup, EcoPaste import, data folder move). */
  imported?: boolean;
  kind?: ClipboardKind;
  /** Set by Rust after an undo-delete; the list reloads and selects this id. */
  restored?: string;
}
