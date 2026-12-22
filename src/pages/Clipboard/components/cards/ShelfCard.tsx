import type {
  CSSProperties,
  DragEvent,
  FC,
  MouseEvent,
  PointerEvent,
  Ref,
} from "react";
import { memo, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { popupClipboardItemMenu, startDragClipboardItem } from "@/commands";
import AssetImage from "@/components/AssetImage";
import Highlight from "@/components/Highlight";
import KeyHint from "@/components/KeyHint";
import { clipboardViewState } from "@/stores/clipboardView";
import { dragState } from "@/stores/dragState";
import type { ClipboardAction, ClipboardItem } from "@/types/clipboard";
import { getItemGroupIds } from "@/utils/clipboardItem";
import { cn } from "@/utils/cn";
import { sanitizeCodeHtml } from "@/utils/codeHtml";
import { formatCopyTime } from "@/utils/format";
import { isMac, isWin } from "@/utils/is";
import { log } from "@/utils/log";
import type { CardFlip } from "../../lib/cardFlip";
import { cardFooter } from "../../lib/cardFooter";
import {
  type CardShape,
  formatAmount,
  formatCalcResult,
  formatCardDate,
  getCardShape,
  getCardTextTier,
} from "../../lib/cardShape";
import { cardTint, cardTypeKey } from "../../lib/cardTint";
import { emailIdentity } from "../../lib/emailIdentity";
import { linkParts } from "../../lib/linkPath";
import { splitPath } from "../../lib/pathParts";
import ShelfColorBody from "./ShelfColorBody";
import ShelfFlipBody from "./ShelfFlipBody";
import ShelfSecretBody from "./ShelfSecretBody";
import ShelfTicketBody from "./ShelfTicketBody";
import SourceIcon from "./SourceIcon";

/** Most pinboard dots shown beside the card title. */
const MAX_PINBOARD_DOTS = 4;

/** A sensitive text the shelf masks. */
interface CardSecret {
  isDrifting: boolean;
  /** The eye button is pressed: show the text until it is let go. */
  onHold: () => void;
  /** The clear text while the card is held. */
  text: string | null;
}

interface ShelfCardProps {
  item: ClipboardItem;
  /** When the shelf was last shown: relative dates ("tomorrow") count from it. */
  now: Date;
  /** The "paste as" format shown instead of the content while the card is turned. */
  flip?: CardFlip | null;
  /** Covers a sensitive text with dust; null shows the summary as it is. */
  secret?: CardSecret | null;
  /** Turns a link's card to its QR code. */
  onShowQr?: () => void;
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
  /** The actions of the card's menu, read when it opens. */
  getAvailableActions: () => ClipboardAction[];
  /** The multi-selection this card belongs to (paste order): its menu's "paste as" covers it. */
  pasteAsIds?: string[];
  /** Pinboards the item belongs to, shown as colored dots in the header. */
  pinboards?: Array<{ color: string | null; id: string; name: string }>;
  rootRef?: Ref<HTMLDivElement>;
}

/**
 * Paste-style card for the bottom shelf: a header tinted with the content type's color
 * (source or custom title and a large app icon), a content preview, and an optional footer.
 *
 * Memoized: the list renders on every key press and scroll step, the card only when one of its
 * props changes. Pass stable functions and objects.
 */
const ShelfCard: FC<ShelfCardProps> = (props) => {
  const {
    item,
    now,
    flip,
    secret,
    onShowQr,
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
    getAvailableActions,
    pasteAsIds,
    pinboards = [],
    rootRef,
  } = props;
  const { t, i18n } = useTranslation("clipboard");
  const { itemId: dragItemId } = useSnapshot(dragState);
  const isDragSource = dragItemId === item.id;
  // Copied code reads "Code · Rust", in its own color.
  const typeKey = cardTypeKey(item);
  const typeName = item.codeLanguageName
    ? t("types.codeIn", { language: item.codeLanguageName })
    : t(`types.${typeKey}`);
  const note = item.note?.trim();
  // The card is tinted glass in the color of its type (see `.shelf-card` in global.scss).
  const cardStyle = {
    "--card-tint": cardTint(item),
  } as CSSProperties;

  const from = item.sourceDeviceName
    ? t("shelf.fromDevice", { name: item.sourceDeviceName })
    : void 0;
  const sourceLabel =
    from || (item.sourceAppId && item.sourceAppName) || typeName;
  const sourceIcon = <SourceIcon from={from} item={item} typeKey={typeKey} />;
  const shape = useMemo(() => {
    return getCardShape(item, i18n.language);
  }, [i18n.language, item]);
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

  /**
   * Only shows the text: the press must not select, paste or drag the card.
   */
  const holdSecret = (event: PointerEvent<HTMLButtonElement>) => {
    if (event.button !== 0) return;

    // Lets go also when the pointer leaves the window while pressed.
    event.currentTarget.setPointerCapture(event.pointerId);
    secret?.onHold();
  };

  /** Moving while pressed must not open the hover preview over the text being read. */
  const keepHold = (event: PointerEvent) => {
    if (event.buttons !== 0) event.stopPropagation();
  };

  const stopCardMouse = (event: MouseEvent) => {
    event.preventDefault();
    event.stopPropagation();
  };

  const handleContextMenu = async (event: MouseEvent) => {
    event.preventDefault();
    const actions = getAvailableActions();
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
        {flip ? (
          <ShelfFlipBody flip={flip} />
        ) : secret && shape.kind === "secret" ? (
          <ShelfSecretBody isDrifting={secret.isDrifting} text={secret.text} />
        ) : (
          <MemoShelfCardBody
            hasFooter={footer !== null}
            item={item}
            locale={i18n.language}
            now={now}
            shape={shape}
          />
        )}
      </div>

      {!flip && footer !== null && (
        <div className="flex h-7 shrink-0 items-center gap-1.5 px-3 text-ant-secondary text-xs">
          {shape.kind === "secret" && (
            <i aria-hidden="true" className="i-lucide:lock size-3 shrink-0" />
          )}
          <span className="truncate">{footer}</span>
          {secret && shape.kind === "secret" && !isMultiSelected && (
            <button
              aria-label={t("card.holdToRead")}
              className="ml-auto flex size-6 shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-ant-secondary hover:bg-ant-fill-secondary hover:text-ant-text"
              onDoubleClick={stopCardMouse}
              onMouseDown={stopCardMouse}
              onPointerDown={holdSecret}
              onPointerMove={keepHold}
              tabIndex={-1}
              title={t("card.holdToRead")}
              type="button"
            >
              <i
                aria-hidden="true"
                className={cn("size-3.5", {
                  "i-lucide:eye": secret.text !== null,
                  "i-lucide:eye-closed": secret.text === null,
                })}
              />
            </button>
          )}
        </div>
      )}
      {!flip && shape.kind === "link" && onShowQr && !isMultiSelected && (
        <button
          aria-label={t("card.showQr")}
          className="absolute right-2 bottom-2 flex size-6 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-ant-secondary hover:bg-ant-fill-secondary hover:text-ant-text"
          onClick={onShowQr}
          onDoubleClick={stopCardMouse}
          onMouseDown={stopCardMouse}
          tabIndex={-1}
          title={t("card.showQr")}
          type="button"
        >
          <i aria-hidden="true" className="i-lucide:qr-code size-3.5" />
        </button>
      )}
      <span className="sr-only">
        {copyTime ? `${typeName} · ${copyTime}` : typeName}
      </span>
    </div>
  );
};

interface ShelfCardBodyProps {
  hasFooter: boolean;
  item: ClipboardItem;
  /** UI language, for dates and numbers formatted in the body. */
  locale: string;
  now: Date;
  shape: CardShape;
}

/**
 * Renders the body of the shelf card using the same shape as its footer.
 */
const ShelfCardBody: FC<ShelfCardBodyProps> = (props) => {
  const { hasFooter, item, locale, now, shape } = props;
  const { keyword } = useSnapshot(clipboardViewState);
  const summary = item.summary ?? "";
  const codeHtml = useMemo(() => {
    return shape.kind === "code" && item.codeLines
      ? sanitizeCodeHtml(item.codeLines.join("\n"))
      : void 0;
  }, [item.codeLines, shape.kind]);

  if (shape.kind === "image") {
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

  if (shape.kind === "files") {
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
          className="flex size-full flex-col items-center justify-center gap-2.5 whitespace-normal p-3"
          title={single.path}
        >
          {single.iconPath ? (
            <AssetImage
              alt=""
              className={cn("size-16 shrink-0", {
                "opacity-50": !single.exists,
              })}
              src={single.iconPath}
            />
          ) : (
            <i
              aria-hidden="true"
              className={cn("size-16 shrink-0 text-ant-secondary", {
                "i-lucide:file": !single.isDir,
                "i-lucide:folder": single.isDir,
                "opacity-50": !single.exists,
              })}
            />
          )}
          <span
            className={cn(
              "line-clamp-2 max-w-full break-words text-center font-semibold text-sm",
              {
                "line-through": !single.exists,
              },
            )}
          >
            <Highlight keyword={keyword} text={single.name} />
          </span>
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

  if (shape.kind === "secret") {
    return (
      <div className="p-3">
        <div className="line-clamp-4 whitespace-pre-wrap break-all font-mono text-lg leading-7">
          <Highlight keyword={keyword} text={summary} />
        </div>
      </div>
    );
  }

  if (shape.kind === "color" && item.colorPreview) {
    return <ShelfColorBody color={item.colorPreview} keyword={keyword} />;
  }

  if (shape.kind === "ticket") {
    return (
      <ShelfTicketBody
        keyword={keyword}
        summary={summary}
        ticket={shape.ticket}
      />
    );
  }

  if (shape.kind === "email") {
    const { initials, name } = emailIdentity(summary);

    return (
      <div className="flex size-full min-w-0 flex-col gap-3 whitespace-normal p-3">
        {initials && (
          <span
            aria-hidden="true"
            className="flex size-14 items-center justify-center rounded-full font-semibold text-ant-light-solid text-xl"
            style={{ background: "var(--card-tint)" }}
          >
            {initials}
          </span>
        )}
        <div className="min-w-0">
          {name && (
            <div className="line-clamp-2 break-words font-semibold text-xl leading-7">
              {name}
            </div>
          )}
          <div className="line-clamp-2 break-all text-ant-secondary text-sm">
            <Highlight keyword={keyword} text={summary} />
          </div>
        </div>
      </div>
    );
  }

  if (shape.kind === "path") {
    const { isFolder, name, parent } = splitPath(summary, isMac);

    return (
      <div className="flex size-full min-w-0 flex-col gap-2 whitespace-normal p-3">
        <span
          className="flex size-10 items-center justify-center rounded-2.5"
          style={{
            background: "color-mix(in srgb, var(--card-tint) 35%, transparent)",
          }}
        >
          <i
            aria-hidden="true"
            className={cn("size-5.5", {
              "i-lucide:file": !isFolder,
              "i-lucide:folder": isFolder,
            })}
          />
        </span>
        <span className="line-clamp-2 break-all font-semibold text-xl leading-7">
          <Highlight keyword={keyword} text={name} />
        </span>
        {parent && (
          <span className="truncate text-ant-secondary text-xs">
            <Highlight keyword={keyword} text={parent} />
          </span>
        )}
      </div>
    );
  }

  // The last line keeps clear (`pr-6`) of the QR button, which lies over the corner.
  if (shape.kind === "link") {
    const preview = item.linkPreview;
    const { host, path } = linkParts(summary);
    const domain = preview?.siteName || host;

    if (preview?.imagePath) {
      return (
        <div className="flex size-full flex-col overflow-hidden">
          <AssetImage
            className="h-28 w-full shrink-0 object-cover"
            fadeIn
            src={preview.imagePath}
          />
          <div className="flex min-h-0 flex-1 flex-col gap-1 p-3">
            {preview.title && (
              <span className="line-clamp-2 font-semibold text-ant-text text-sm leading-snug">
                <Highlight keyword={keyword} text={preview.title} />
              </span>
            )}
            <span className="mt-auto flex min-w-0 items-center gap-1.5 pr-6 text-ant-secondary text-xs">
              {preview.iconPath && (
                <AssetImage
                  className="size-3.5 shrink-0 rounded-0.5"
                  src={preview.iconPath}
                />
              )}
              <span className="truncate">{domain || summary}</span>
            </span>
          </div>
        </div>
      );
    }

    return (
      <div className="flex size-full min-w-0 flex-col gap-1.5 whitespace-normal p-3">
        {preview?.iconPath ? (
          <AssetImage
            alt=""
            className="size-10 shrink-0 rounded-2.5"
            src={preview.iconPath}
          />
        ) : (
          <span
            className="flex size-10 shrink-0 items-center justify-center rounded-2.5 text-ant-light-solid"
            style={{ background: "var(--card-tint)" }}
          >
            <i aria-hidden="true" className="i-lucide:globe size-5.5" />
          </span>
        )}
        {domain && (
          <span className="mt-1 line-clamp-2 break-words font-semibold text-xl leading-7">
            <Highlight keyword={keyword} text={domain} />
          </span>
        )}
        {preview?.title && (
          <span className="line-clamp-2 break-words text-sm">
            <Highlight keyword={keyword} text={preview.title} />
          </span>
        )}
        {path && (
          <span className="mt-auto truncate pr-6 text-ant-secondary text-xs">
            <Highlight keyword={keyword} text={path} />
          </span>
        )}
      </div>
    );
  }

  const codeClass =
    "size-full overflow-hidden whitespace-pre p-3 font-mono text-ant-text text-xs leading-4.5";

  // While searching, code stays monospace but shows the matches instead of the colors.
  if (codeHtml !== void 0 && keyword) {
    return (
      <div className={codeClass}>
        <Highlight keyword={keyword} text={summary} />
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

  if (shape.kind === "emoji") {
    return (
      <div className="flex size-full items-center justify-center p-3 text-7xl leading-none">
        <Highlight keyword={keyword} text={summary.trim()} />
      </div>
    );
  }

  if (
    shape.kind === "number" ||
    shape.kind === "iban" ||
    shape.kind === "phone"
  ) {
    return (
      <div
        className={cn("p-3", {
          "font-medium font-mono text-xl leading-8 tracking-wide":
            shape.kind === "iban",
          "font-medium text-2xl tabular-nums leading-8": shape.kind === "phone",
          "font-mono font-semibold text-4xl tabular-nums tracking-wide":
            shape.kind === "number",
        })}
      >
        <div
          className={cn("whitespace-pre-wrap break-words", {
            "line-clamp-1": shape.kind === "number" && !keyword,
          })}
        >
          <Highlight
            keyword={keyword}
            text={keyword ? summary : shape.formatted}
          />
        </div>
      </div>
    );
  }

  if (shape.kind === "date") {
    if (keyword) {
      return (
        <div className="whitespace-pre-wrap break-words p-3 font-semibold text-2xl leading-8">
          <Highlight keyword={keyword} text={summary} />
        </div>
      );
    }

    const { day, relative, time } = formatCardDate(shape, locale, now);

    return (
      <div className="flex size-full min-w-0 flex-col whitespace-normal p-3">
        <span className="font-semibold text-2xl leading-8">{day}</span>
        {time && <span className="text-xl tabular-nums leading-7">{time}</span>}
        <span className="mt-1 text-ant-secondary text-sm">{relative}</span>
        <span className="mt-auto truncate font-mono text-ant-secondary text-xs">
          {summary.trim()}
        </span>
      </div>
    );
  }

  if (shape.kind === "amount") {
    const amount = formatAmount(shape, locale);

    return (
      <div className="whitespace-pre-wrap break-words p-3 font-semibold text-3xl tabular-nums leading-9">
        <Highlight keyword={keyword} text={keyword ? summary : amount} />
      </div>
    );
  }

  if (shape.kind === "calc") {
    const result = formatCalcResult(shape.result, locale);

    return (
      <div className="flex min-w-0 flex-col gap-1 p-3">
        <span
          className={cn("line-clamp-2 break-all font-mono text-sm", {
            "text-ant-secondary": !keyword,
          })}
        >
          <Highlight keyword={keyword} text={summary.trim()} />
        </span>
        {!keyword && (
          <span className="truncate font-semibold text-3xl tabular-nums leading-9">
            = {result}
          </span>
        )}
      </div>
    );
  }

  if (shape.kind === "table") {
    if (keyword) {
      return (
        <div className={codeClass}>
          <Highlight keyword={keyword} text={summary} />
        </div>
      );
    }

    return (
      <div className="p-3">
        <table className="w-full table-fixed border-collapse text-xs">
          <tbody>
            {shape.rows.map((row, rowIndex) => {
              return (
                <tr
                  className={cn({
                    "border-ant-border border-b":
                      rowIndex < shape.rows.length - 1,
                    "font-semibold": rowIndex === 0,
                  })}
                  // biome-ignore lint/suspicious/noArrayIndexKey: rows are rebuilt from the summary, never reordered
                  key={rowIndex}
                >
                  {row.map((cell, cellIndex) => {
                    return (
                      // biome-ignore lint/suspicious/noArrayIndexKey: cells are rebuilt from the summary, never reordered
                      <td className="truncate px-1.5 py-1" key={cellIndex}>
                        {cell}
                      </td>
                    );
                  })}
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    );
  }

  const tier = shape.kind === "text" ? shape.tier : getCardTextTier(summary);

  return (
    <div className="size-full p-3">
      <div
        className={cn("max-h-full whitespace-pre-wrap break-words", {
          "line-clamp-4 font-semibold text-3xl leading-9 tracking-tight":
            tier === "headline",
          "line-clamp-5": tier === "medium" && hasFooter,
          "line-clamp-5 font-medium text-2xl leading-8": tier === "large",
          "line-clamp-6": tier === "medium" && !hasFooter,
          "line-clamp-7 text-sm leading-5": tier === "long",
          "text-lg leading-7": tier === "medium",
        })}
      >
        <Highlight keyword={keyword} text={summary} />
      </div>
    </div>
  );
};

/** Skipped when only the frame of the card changes: number hint, selection, handlers. */
const MemoShelfCardBody = memo(ShelfCardBody);

export default memo(ShelfCard);
