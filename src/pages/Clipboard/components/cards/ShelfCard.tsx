import type {
  CSSProperties,
  DragEvent,
  FC,
  MouseEvent,
  PointerEvent,
  Ref,
} from "react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { popupClipboardItemMenu, startDragClipboardItem } from "@/commands";
import AssetImage from "@/components/AssetImage";
import DeviceIcon from "@/components/DeviceIcon";
import Highlight from "@/components/Highlight";
import KeyHint from "@/components/KeyHint";
import ReceivedMeta from "@/components/ReceivedMeta";
import { TYPE_HEADER_COLORS } from "@/constants/brand";
import { clipboardViewState } from "@/stores/clipboardView";
import { dragState } from "@/stores/dragState";
import type { ClipboardAction, ClipboardItem } from "@/types/clipboard";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { sanitizeCodeHtml } from "@/utils/codeHtml";
import { isWin } from "@/utils/is";
import { log } from "@/utils/log";

/** Most pinboard dots shown in the card header; more would overflow the time line. */
const MAX_PINBOARD_DOTS = 4;
/** Cards past this position enter together with it, so a long shelf does not take long to appear. */
const MAX_ENTER_STAGGER = 8;
/** Paste-like: short texts are shown larger so a card is not mostly empty. */
const SHORT_TEXT_CHARS = 40;
const MEDIUM_TEXT_CHARS = 140;

interface ShelfCardProps {
  item: ClipboardItem;
  isSelected?: boolean;
  /** Part of the multi-selection (Ctrl/Shift+click) that Enter pastes together. */
  isMultiSelected?: boolean;
  /** "1"–"9" / "0": shown on the app icon while Ctrl is held; Ctrl+digit quick-pastes. */
  hintKey?: string;
  onQuickPaste?: () => void;
  onPointerEnter?: (event: PointerEvent<HTMLDivElement>) => void;
  onPointerLeave?: () => void;
  onPointerMove?: (event: PointerEvent<HTMLDivElement>) => void;
  onMouseDown?: (event: MouseEvent<HTMLDivElement>) => void;
  onAuxClick?: (event: MouseEvent<HTMLDivElement>) => void;
  onDoubleClick?: (event: MouseEvent<HTMLDivElement>) => void;
  availableActions?: ClipboardAction[];
  /** The multi-selection this card belongs to (paste order): its menu's "paste as" covers it. */
  pasteAsIds?: string[];
  /** Pinboards the item belongs to, shown as colored dots in the header. */
  pinboards?: Array<{ color: string | null; id: string; name: string }>;
  /**
   * Position among the visible cards (0 = first on screen): when the shelf opens they enter one
   * after another, also when it reopens scrolled.
   */
  enterOrder?: number;
  rootRef?: Ref<HTMLDivElement>;
}

/**
 * Paste-style card for the bottom shelf: a header tinted with the content type's color
 * (type + relative time + large app icon), a big content preview, and a metadata footer.
 */
const ShelfCard: FC<ShelfCardProps> = (props) => {
  const {
    item,
    isSelected,
    isMultiSelected,
    hintKey,
    onQuickPaste,
    onPointerEnter,
    onPointerLeave,
    onPointerMove,
    onMouseDown,
    onAuxClick,
    onDoubleClick,
    availableActions,
    pasteAsIds,
    pinboards = [],
    enterOrder = 0,
    rootRef,
  } = props;
  const { t, i18n } = useTranslation("clipboard");
  const { itemId: dragItemId } = useSnapshot(dragState);
  const isDragSource = dragItemId === item.id;
  // Copied code reads "Code · Rust", in its own color.
  const typeKey = item.codeLanguageName ? "code" : (item.subKind ?? item.kind);
  const typeName = item.codeLanguageName
    ? t("types.codeIn", { language: item.codeLanguageName })
    : t(`types.${typeKey}`);
  const typeLabel = item.note?.trim() || typeName;
  // The card is tinted glass in the color of its type (see `.shelf-card` in global.scss).
  const cardStyle = {
    "--card-index": Math.min(Math.max(0, enterOrder), MAX_ENTER_STAGGER),
    "--card-tint": TYPE_HEADER_COLORS[typeKey] ?? TYPE_HEADER_COLORS.text,
  } as CSSProperties;

  const from = item.sourceDeviceName
    ? t("shelf.fromDevice", { name: item.sourceDeviceName })
    : void 0;
  const sourceIcon = renderSourceIcon(item, from);

  const handleDragStart = async (event: DragEvent) => {
    event.preventDefault();
    dragState.itemId = item.id;

    try {
      await startDragClipboardItem(item.id);
      // Windows: the command returns after the drop. macOS: it returns as soon as the drag is
      // queued, so the state stays set until `drag-out://ended` clears it.
      if (isWin) dragState.itemId = null;
    } catch (error) {
      dragState.itemId = null;
      log.warn("start drag failed", error);
    }
  };

  const handleContextMenu = async (event: MouseEvent) => {
    event.preventDefault();
    const actions = availableActions ?? item.availableActions ?? [];
    if (actions.length === 0) return;

    await popupClipboardItemMenu(
      item.id,
      [...actions],
      getItemGroupIds(item),
      item.isFavorite,
      item.isPinned,
      Boolean(item.note),
      { pasteAsIds },
    );
  };

  return (
    <div
      aria-selected={isSelected || isMultiSelected}
      className={cn(
        "shelf-card relative flex h-full flex-col overflow-hidden rounded-4 outline-2 outline-solid outline-transparent outline-offset-3 transition-[outline-color,transform,opacity] duration-150 ease-out motion-reduce:transition-none",
        {
          // The highlighted card is marked by the sliding ring in the list; each card of the
          // multi-selection gets a ring of the same size and gap (outline 2 + offset 3 = the
          // ring's 5 px), without its glow, so the moving one still stands out.
          "outline-ant-primary": isMultiSelected,
          "scale-95 opacity-45": isDragSource,
        },
      )}
      draggable
      onAuxClick={onAuxClick}
      onContextMenu={handleContextMenu}
      onDoubleClick={onDoubleClick}
      onDragStart={handleDragStart}
      onMouseDown={onMouseDown}
      onPointerEnter={onPointerEnter}
      onPointerLeave={onPointerLeave}
      onPointerMove={onPointerMove}
      ref={rootRef}
      role="option"
      style={cardStyle}
      tabIndex={-1}
    >
      {isMultiSelected && (
        <span className="absolute right-2 bottom-2 z-10 flex size-5 items-center justify-center rounded-full bg-ant-primary text-ant-bg-base">
          <span className="i-lucide:check size-3.5" />
        </span>
      )}

      <div className="relative flex h-15 shrink-0 items-center justify-between gap-2 overflow-hidden px-3 text-ant-text">
        <div className="flex min-w-0 flex-col">
          <span className="truncate font-semibold text-base leading-5">
            {typeLabel}
          </span>
          <span className="flex items-center gap-1.5 text-xs leading-4">
            <span className="truncate opacity-75">
              {relativeTime(item.createdAt, i18n.language, t("shelf.justNow"))}
            </span>
            {pinboards.slice(0, MAX_PINBOARD_DOTS).map((pinboard) => {
              return (
                <span
                  aria-label={pinboard.name}
                  className="size-2 shrink-0 rounded-full bg-ant-light-solid ring-1 ring-ant-bg-base"
                  key={pinboard.id}
                  role="img"
                  style={
                    pinboard.color ? { background: pinboard.color } : void 0
                  }
                  title={pinboard.name}
                />
              );
            })}
          </span>
        </div>

        <div className="relative shrink-0">
          {hintKey ? (
            <KeyHint
              className="bg-ant-primary text-ant-bg-base shadow-md"
              hintKey={hintKey}
              onKeyPress={onQuickPaste}
              placement="corner"
            >
              {sourceIcon}
            </KeyHint>
          ) : (
            sourceIcon
          )}
          {item.isPinned ? (
            // iOS-style badge on the app icon's corner.
            <span
              aria-label={t("shelf.pinned")}
              className="shelf-pin-badge"
              role="img"
              title={t("shelf.pinned")}
            >
              <i aria-hidden="true" className="i-ph:push-pin-fill" />
            </span>
          ) : null}
        </div>
      </div>

      <div className="relative min-h-0 flex-1 overflow-hidden">
        <ShelfCardBody item={item} />
      </div>

      <div className="flex h-7 shrink-0 items-center px-3 text-ant-secondary text-xs">
        <ReceivedMeta from={from} meta={footerText(item, t)} />
      </div>
    </div>
  );
};

/**
 * The large icon in the header: the device of a received card, else the source app.
 */
function renderSourceIcon(item: ClipboardItem, from?: string) {
  if (from) {
    return (
      <DeviceIcon
        className="size-11 rounded-2.5 bg-ant-elevated p-2.5 shadow-md"
        label={from}
      />
    );
  }

  if (item.sourceAppId) {
    return (
      <AssetImage
        alt={item.sourceAppName}
        className="size-11 drop-shadow-md"
        src={item.sourceAppIconPath}
      />
    );
  }

  return (
    <img
      alt=""
      className="pointer-events-none size-11 drop-shadow-md"
      src="/logo.png"
    />
  );
}

const ShelfCardBody: FC<{ item: ClipboardItem }> = (props) => {
  const { item } = props;
  const { keyword } = useSnapshot(clipboardViewState);
  const codeHtml = useMemo(() => {
    return item.codeLines
      ? sanitizeCodeHtml(item.codeLines.join("\n"))
      : void 0;
  }, [item.codeLines]);

  if (item.kind === "image") {
    return (
      <div className="shelf-checker flex size-full items-center justify-center">
        <AssetImage
          className="max-h-full max-w-full object-contain"
          src={item.imageThumbnailPath}
        />
      </div>
    );
  }

  if (item.kind === "files") {
    const entries = item.fileEntries ?? [];
    // Until its thumbnail is made, a one-image files card shows the file icon below.
    if (item.filesPreviewKind === "imagePreview" && item.imageThumbnailPath) {
      return (
        <AssetImage
          className="size-full object-cover"
          src={item.imageThumbnailPath}
        />
      );
    }

    const [single] = entries;
    if (entries.length === 1 && single) {
      return (
        <div
          className="flex size-full items-center justify-center p-3"
          title={single.path}
        >
          <AssetImage
            className={cn("size-20", { "opacity-50": !single.exists })}
            src={single.iconPath}
          />
        </div>
      );
    }

    return (
      <div className="flex flex-col gap-1.5 p-3 text-sm">
        {entries.slice(0, 6).map((entry) => {
          return (
            <div
              className="flex items-center gap-2"
              key={entry.path}
              title={entry.path}
            >
              <AssetImage className="size-6 shrink-0" src={entry.iconPath} />
              <Highlight
                className={cn("truncate", { "line-through": !entry.exists })}
                keyword={keyword}
                text={entry.name}
              />
            </div>
          );
        })}
      </div>
    );
  }

  if (item.subKind === "color" && item.colorPreview) {
    const style: CSSProperties = { background: item.colorPreview };

    return (
      <div className="flex size-full items-end p-3" style={style}>
        <span className="shelf-color-chip rounded-1.5 px-1.5 py-0.5 font-mono text-xs">
          {item.colorPreview}
        </span>
      </div>
    );
  }

  const preview = item.linkPreview;
  if (
    item.subKind === "url" &&
    preview &&
    (preview.imagePath || preview.title)
  ) {
    const text = item.summary ?? "";

    return (
      <div className="flex size-full flex-col overflow-hidden">
        {preview.imagePath && (
          <AssetImage
            className="h-28 w-full shrink-0 object-cover"
            src={preview.imagePath}
          />
        )}
        <div className="flex min-h-0 flex-1 flex-col gap-1 p-3">
          {preview.title && (
            <span className="line-clamp-2 font-semibold text-ant-text text-sm leading-snug">
              <Highlight keyword={keyword} text={preview.title} />
            </span>
          )}
          <span className="mt-auto flex min-w-0 items-center gap-1.5 text-ant-secondary text-xs">
            {preview.iconPath && (
              <AssetImage
                className="size-3.5 shrink-0 rounded-0.5"
                src={preview.iconPath}
              />
            )}
            <span className="truncate">
              {preview.siteName ?? linkHost(text)}
            </span>
          </span>
        </div>
      </div>
    );
  }

  if (item.subKind === "url" || item.subKind === "email") {
    const text = item.summary ?? "";

    return (
      <div className="flex size-full flex-col gap-1 p-3">
        <span className="truncate text-ant-secondary text-xs">
          {linkHost(text)}
        </span>
        <span className="line-clamp-5 break-all text-ant-text text-sm leading-snug">
          <Highlight keyword={keyword} text={text} />
        </span>
      </div>
    );
  }

  const codeClass =
    "size-full overflow-hidden whitespace-pre p-3 font-mono text-ant-text text-xs leading-4.5";

  // While searching, code stays monospace but shows the matches instead of the colors.
  if (codeHtml !== void 0 && keyword) {
    return (
      <div className={codeClass}>
        <Highlight keyword={keyword} text={item.summary ?? ""} />
      </div>
    );
  }

  if (codeHtml !== void 0) {
    return (
      <div
        className={cn("code-lines", codeClass)}
        // Rust-made spans, sanitized to `<span class="hl-*">` only.
        dangerouslySetInnerHTML={{ __html: codeHtml }}
      />
    );
  }

  const textLength = (item.summary ?? "").trim().length;

  return (
    <div
      className={cn("whitespace-pre-wrap break-words p-3 text-ant-text", {
        "line-clamp-4 font-medium text-lg leading-snug":
          textLength <= SHORT_TEXT_CHARS,
        "line-clamp-6 text-base leading-snug":
          textLength > SHORT_TEXT_CHARS && textLength <= MEDIUM_TEXT_CHARS,
        "line-clamp-9 text-sm": textLength > MEDIUM_TEXT_CHARS,
      })}
    >
      <Highlight keyword={keyword} text={item.summary ?? ""} />
    </div>
  );
};

function linkHost(text: string) {
  try {
    const { hostname } = new URL(text.trim());
    // `mailto:` (and other opaque URLs) parse with an empty host: fall back to the domain.
    if (hostname) return hostname.replace(/^www\./, "");
  } catch {
    // Not a URL (a bare email address): the domain below.
  }

  return text.split("@").pop() ?? text;
}

function relativeTime(iso: string, locale: string, justNow: string) {
  const seconds = Math.round((Date.parse(iso) - Date.now()) / 1000);
  if (Number.isNaN(seconds)) return "";
  if (Math.abs(seconds) < 45) return justNow;

  const format = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const units: [Intl.RelativeTimeFormatUnit, number][] = [
    ["year", 31_536_000],
    ["month", 2_592_000],
    ["week", 604_800],
    ["day", 86_400],
    ["hour", 3_600],
    ["minute", 60],
  ];
  for (const [unit, size] of units) {
    if (Math.abs(seconds) >= size)
      return format.format(Math.round(seconds / size), unit);
  }

  return justNow;
}

function footerText(
  item: ClipboardItem,
  t: (key: string, options?: Record<string, unknown>) => string,
) {
  if (item.kind === "image" && item.width && item.height) {
    return `${item.width} × ${item.height}`;
  }

  if (item.kind === "files") {
    const entries = item.fileEntries ?? [];
    if (entries.length === 1 && entries[0]) return entries[0].name;

    return t("shelf.files", { count: entries.length });
  }

  const count = item.size ?? item.summary?.length ?? 0;

  return t("shelf.characters", { count });
}

export default ShelfCard;
