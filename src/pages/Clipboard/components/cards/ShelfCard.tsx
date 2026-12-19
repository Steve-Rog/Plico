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
import Highlight from "@/components/Highlight";
import KeyHint from "@/components/KeyHint";
import { TYPE_HEADER_COLORS } from "@/constants/brand";
import { clipboardViewState } from "@/stores/clipboardView";
import { dragState } from "@/stores/dragState";
import type { ClipboardAction, ClipboardItem } from "@/types/clipboard";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { sanitizeCodeHtml } from "@/utils/codeHtml";
import { formatCopyTime } from "@/utils/format";
import { isWin } from "@/utils/is";
import { log } from "@/utils/log";
import { cardFooter } from "../../lib/cardFooter";
import { getCardShape, MEDIUM_TEXT_CHARS } from "../../lib/cardShape";
import SourceIcon from "./SourceIcon";

/** Most pinboard dots shown beside the card title. */
const MAX_PINBOARD_DOTS = 4;
/** Paste-like: short texts are shown larger so a card is not mostly empty. */
const SHORT_TEXT_CHARS = 40;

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
  rootRef?: Ref<HTMLDivElement>;
}

/**
 * Paste-style card for the bottom shelf: a header tinted with the content type's color
 * (source or custom title and a large app icon), a content preview, and an optional footer.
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
  const note = item.note?.trim();
  // The card is tinted glass in the color of its type (see `.shelf-card` in global.scss).
  const cardStyle = {
    "--card-tint": TYPE_HEADER_COLORS[typeKey] ?? TYPE_HEADER_COLORS.text,
  } as CSSProperties;

  const from = item.sourceDeviceName
    ? t("shelf.fromDevice", { name: item.sourceDeviceName })
    : void 0;
  const sourceLabel =
    from || (item.sourceAppId && item.sourceAppName) || typeName;
  const sourceIcon = <SourceIcon from={from} item={item} typeKey={typeKey} />;
  const shape = getCardShape(item);
  const footer = cardFooter(item, shape, t, i18n.language);
  const copyTime = formatCopyTime(item.createdAt, i18n.language);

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
        "shelf-card relative flex h-full flex-col overflow-hidden rounded-4 outline-2 outline-solid outline-transparent outline-offset-3 transition-[outline-color,transform,scale,opacity] duration-$motion-press ease-$motion-ease-out motion-reduce:transition-none",
        {
          "motion-safe:active:scale-98": !isDragSource,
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
          <div className="flex min-w-0 items-center gap-1.5">
            <span
              className={cn("truncate leading-5", {
                "font-medium text-sm": !note,
                "font-semibold text-base": Boolean(note),
              })}
              title={note || from}
            >
              {note || sourceLabel}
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
          </div>
          {note && (
            <span
              className="truncate text-ant-secondary text-xs leading-4"
              title={from}
            >
              {sourceLabel}
            </span>
          )}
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

      {footer !== null && (
        <div className="flex h-7 shrink-0 items-center gap-1.5 px-3 text-ant-secondary text-xs">
          {shape.kind === "secret" && (
            <i aria-hidden="true" className="i-lucide:lock size-3 shrink-0" />
          )}
          <span className="truncate">{footer}</span>
        </div>
      )}
      <span className="sr-only">
        {copyTime ? `${typeName} · ${copyTime}` : typeName}
      </span>
    </div>
  );
};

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
          fadeIn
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
          fadeIn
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
            fadeIn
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

export default ShelfCard;
