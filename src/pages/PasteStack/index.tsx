import { useEventListener, useMount } from "ahooks";
import { Button } from "antd";
import type { CSSProperties, FC } from "react";
import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import { useSnapshot } from "valtio";
import {
  clearPasteStack,
  closePasteStack,
  getPasteStack,
  removeFromPasteStack,
  reversePasteStack,
} from "@/commands";
import AssetImage from "@/components/AssetImage";
import Tooltip from "@/components/Tooltip";
import { TAURI_EVENT } from "@/constants/events";
import { TYPE_ICONS } from "@/constants/typeIcons";
import { useSlotShift } from "@/hooks/useSlotShift";
import { useTauriListen } from "@/hooks/useTauriListen";
import { cardFooter } from "@/pages/Clipboard/lib/cardFooter";
import { cardLine } from "@/pages/Clipboard/lib/cardLine";
import { getCardShape } from "@/pages/Clipboard/lib/cardShape";
import { cardTint, cardTypeKey } from "@/pages/Clipboard/lib/cardTint";
import { emailIdentity } from "@/pages/Clipboard/lib/emailIdentity";
import { settingsState } from "@/stores/settings";
import type { ClipboardItem } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { isMac, isWin } from "@/utils/is";
import { formatRecordedShortcut } from "@/utils/shortcut";

/**
 * Px from one row to the next: the `size-10` picture, the row's `p-1.5` twice and the slot's
 * `pb-1.5`.
 */
const ROW_STEP = 58;

/**
 * Virtuoso row key: the item id, stable across reorders.
 */
const computeKey = (_index: number, item: ClipboardItem) => {
  return item.id;
};

interface StackRowProps {
  index: number;
  item: ClipboardItem;
  onRemove: (id: string) => void;
}

/**
 * One stacked item: a preview tile, a condensed card body, and its source and detail. The first
 * row is the next to paste. Rows slide to their new places when the stack changes.
 */
const StackRow: FC<StackRowProps> = (props) => {
  const { index, item, onRemove } = props;
  const { t, i18n } = useTranslation("clipboard");
  const slotRef = useRef<HTMLDivElement>(null);
  const [failedBadgeSrc, setFailedBadgeSrc] = useState<string>();
  const [failedFaviconSrc, setFailedFaviconSrc] = useState<string>();

  const typeKey = cardTypeKey(item);
  const isNext = index === 0;
  const tintStyle = { "--card-tint": cardTint(item) } as CSSProperties;
  const shape = getCardShape(item, i18n.language);
  const isSensitive = shape.kind === "secret";
  // Give the next marker and sensitive warning room on the same line.
  const isSensitiveNext = isSensitive && isNext;
  const line = cardLine(item, shape, t, i18n.language, isMac, new Date());
  const note = item.note?.trim();
  const typeLabel = item.codeLanguageName
    ? t("types.codeIn", { language: item.codeLanguageName })
    : t(`types.${typeKey}`);
  const label = note || line.text || typeLabel;
  const mono = line.mono && !note;
  const from = item.sourceDeviceName
    ? t("shelf.fromDevice", { name: item.sourceDeviceName })
    : void 0;
  const source = from || (item.sourceAppId ? item.sourceAppName : void 0);
  const detail = line.detail ?? cardFooter(item, shape, t, i18n.language);
  const badgeSrc =
    !from && !item.sourceDeviceId && item.sourceAppId
      ? item.sourceAppIconPath
      : void 0;
  const swatch = shape.kind === "color" ? item.colorPreview : void 0;
  const thumbnail =
    shape.kind === "image" || shape.kind === "files"
      ? (item.imageThumbnailPath ?? item.fileEntries?.[0]?.iconPath)
      : void 0;
  const favicon = shape.kind === "link" ? item.linkPreview?.iconPath : void 0;
  const initials =
    shape.kind === "email" ? emailIdentity(item.summary ?? "").initials : "";

  useSlotShift({ axis: "y", index, ref: slotRef, step: ROW_STEP });

  const markBadgeFailed = () => {
    setFailedBadgeSrc(badgeSrc);
  };

  const markFaviconFailed = () => {
    setFailedFaviconSrc(favicon ?? void 0);
  };

  const remove = () => {
    onRemove(item.id);
  };

  return (
    <div className="px-2 pb-1.5" ref={slotRef}>
      <div
        className={cn(
          "paste-stack-row flex items-center rounded-2.5 p-1.5 pr-1",
          {
            "gap-2.5": !isSensitiveNext,
            "paste-stack-row-next": isNext,
          },
        )}
        style={tintStyle}
      >
        <span
          className={cn(
            "paste-stack-thumb relative size-10 shrink-0 overflow-visible rounded-2",
            { "mr-1": isSensitiveNext },
          )}
        >
          <span className="flex size-full items-center justify-center overflow-hidden rounded-2">
            {swatch ? (
              <span className="size-full" style={{ background: swatch }} />
            ) : thumbnail ? (
              <AssetImage
                alt=""
                className="max-h-full max-w-full object-contain"
                src={thumbnail}
              />
            ) : favicon && favicon !== failedFaviconSrc ? (
              <AssetImage
                alt=""
                className="size-6 rounded-2"
                onError={markFaviconFailed}
                src={favicon}
              />
            ) : initials ? (
              <span
                aria-hidden="true"
                className="flex size-8 items-center justify-center rounded-full font-semibold text-ant-light-solid text-xs"
                style={{ background: "var(--card-tint)" }}
              >
                {initials}
              </span>
            ) : (
              <i
                aria-hidden="true"
                className={cn(TYPE_ICONS[typeKey] ?? TYPE_ICONS.text, "size-5")}
              />
            )}
          </span>
          {badgeSrc && badgeSrc !== failedBadgeSrc && (
            <AssetImage
              alt=""
              className="absolute -right-1 -bottom-1 size-4 drop-shadow-sm"
              onError={markBadgeFailed}
              src={badgeSrc}
            />
          )}
        </span>

        <span className="flex min-w-0 flex-1 flex-col">
          <span
            className={cn("truncate", {
              "font-mono text-xs": mono,
              "text-sm": !mono,
            })}
            title={label}
          >
            {label}
          </span>
          <span className="flex min-w-0 items-center gap-1 text-ant-secondary text-xs">
            {(isNext || source || !isSensitive) && (
              <span
                className={cn("flex min-w-0 items-center", {
                  "gap-0.5 overflow-hidden": isSensitive,
                  "gap-1": !isSensitive,
                })}
              >
                {isNext && (
                  <span className="shrink-0 font-semibold text-ant-primary">
                    {t("pasteStack.next")}
                  </span>
                )}
                {isNext && (source || detail) && (
                  <span aria-hidden="true">·</span>
                )}
                {(source || !isSensitive) && (
                  <span className="min-w-0 truncate">
                    {source}
                    {source && detail && " · "}
                    {!isSensitive &&
                      (detail || (!isNext && !source && typeLabel))}
                  </span>
                )}
              </span>
            )}
            {isSensitive && (
              <span className="flex shrink-0 items-center gap-0.5 whitespace-nowrap">
                <i aria-hidden="true" className="i-lucide:lock size-3" />
                {detail}
              </span>
            )}
          </span>
        </span>

        <Tooltip title={t("pasteStack.remove")}>
          <Button
            aria-label={t("pasteStack.remove")}
            icon={<i aria-hidden="true" className="i-lucide:x size-3.5" />}
            onClick={remove}
            size="small"
            type="text"
          />
        </Tooltip>
      </div>
    </div>
  );
};

/**
 * Floating Paste Stack panel. Rust owns the stack and tells every change with
 * `paste-stack://updated`; the page re-reads the decorated items then and only renders them. The
 * window never takes focus, so the buttons are plain clicks and there are no keyboard shortcuts.
 */
const PasteStack: FC = () => {
  const { t } = useTranslation("clipboard");
  const { shortcuts } = useSnapshot(settingsState);
  const [items, setItems] = useState<ClipboardItem[]>([]);
  const [loaded, setLoaded] = useState(false);
  /** Answers can arrive out of order after a burst of events: only the latest one is kept. */
  const requestRef = useRef(0);

  const nextKeys = formatRecordedShortcut(shortcuts.pasteStackNext);
  const copyKeys = formatRecordedShortcut("CmdOrCtrl+C");

  const reload = async () => {
    requestRef.current += 1;
    const request = requestRef.current;

    try {
      const view = await getPasteStack();
      if (request !== requestRef.current) return;

      setItems(view.items);
    } catch {
      // `call` already reported the reason; the last list stays.
    } finally {
      // Even after a failure the panel shows its list or empty state, never a blank page.
      if (request === requestRef.current) setLoaded(true);
    }
  };

  useMount(reload);

  /**
   * A card dragged from the shelf over the panel: show the copy cursor. Rust adds it on the drop
   * (`drag_out::tracker`); the page only stops the webview from opening the dropped data.
   */
  const handleDragOver = (event: DragEvent) => {
    event.preventDefault();

    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
  };

  const handleDrop = (event: DragEvent) => {
    event.preventDefault();
  };

  useEventListener("dragover", handleDragOver);
  useEventListener("drop", handleDrop);

  useTauriListen(TAURI_EVENT.PASTE_STACK_UPDATED, reload);
  // An item of the stack may be edited or masked meanwhile.
  useTauriListen(TAURI_EVENT.CLIPBOARD_UPDATED, (event) => {
    // LAN receives only add cards or move an existing History row forward.
    if (!event.payload.received) void reload();
  });
  useTauriListen(TAURI_EVENT.CLIPBOARD_TEXT_EDITED, reload);

  const handleRemove = async (id: string) => {
    try {
      await removeFromPasteStack(id);
    } catch {
      // `call` already reported the reason.
    }
  };

  const reverse = async () => {
    try {
      await reversePasteStack();
    } catch {
      // `call` already reported the reason.
    }
  };

  const clear = async () => {
    try {
      await clearPasteStack();
    } catch {
      // `call` already reported the reason.
    }
  };

  const close = async () => {
    try {
      await closePasteStack();
    } catch {
      // `call` already reported the reason.
    }
  };

  const renderRow = (index: number, item: ClipboardItem) => {
    return <StackRow index={index} item={item} onRemove={handleRemove} />;
  };

  const empty = loaded && items.length === 0;

  return (
    <div
      className={cn(
        "paste-stack-page flex h-screen flex-col overflow-hidden rounded-3.5",
        { "paste-stack-page-opaque": isWin },
      )}
    >
      <header className="flex shrink-0 items-center gap-2 py-2 pr-2 pl-3.5">
        <i
          aria-hidden="true"
          className="i-lucide:layers size-4 text-ant-primary"
        />
        <span className="flex-1 truncate font-semibold text-base">
          {t("pasteStack.title")}
        </span>
        {items.length > 0 && (
          <span className="text-ant-secondary text-sm tabular-nums">
            {t("pasteStack.count", { count: items.length })}
          </span>
        )}
        <Tooltip title={t("pasteStack.close")}>
          <Button
            aria-label={t("pasteStack.close")}
            icon={<i aria-hidden="true" className="i-lucide:x size-4" />}
            onClick={close}
            size="small"
            type="text"
          />
        </Tooltip>
      </header>

      {empty ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2 px-6 text-center">
          <i
            aria-hidden="true"
            className="i-lucide:layers size-8 text-ant-quaternary"
          />
          <span className="font-medium text-sm">{t("pasteStack.empty")}</span>
          <span className="text-ant-secondary text-xs leading-relaxed">
            {t("pasteStack.emptyHint", { copyKeys })}
          </span>
        </div>
      ) : (
        <Virtuoso
          className="min-h-0 flex-1"
          computeItemKey={computeKey}
          data={items}
          itemContent={renderRow}
        />
      )}

      <footer className="flex shrink-0 items-center gap-1 border-ant-border-secondary border-t py-2 pr-2 pl-3.5">
        <span className="flex-1 truncate text-ant-secondary text-xs">
          {nextKeys
            ? t("pasteStack.nextHint", { keys: nextKeys })
            : t("pasteStack.nextHintMissing")}
        </span>
        <Tooltip title={t("pasteStack.reverse")}>
          <Button
            aria-label={t("pasteStack.reverse")}
            disabled={items.length < 2}
            icon={
              <i aria-hidden="true" className="i-lucide:arrow-down-up size-4" />
            }
            onClick={reverse}
            size="small"
            type="text"
          >
            {t("pasteStack.reverseShort")}
          </Button>
        </Tooltip>
        <Tooltip title={t("pasteStack.clear")}>
          <Button
            aria-label={t("pasteStack.clear")}
            disabled={items.length === 0}
            icon={<i aria-hidden="true" className="i-lucide:trash-2 size-4" />}
            onClick={clear}
            size="small"
            type="text"
          >
            {t("pasteStack.clearShort")}
          </Button>
        </Tooltip>
      </footer>
    </div>
  );
};

export default PasteStack;
