import { Empty } from "antd";
import type { TFunction } from "i18next";
import type { FC } from "react";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso } from "react-virtuoso";
import type {
  ClipboardPreviewFileEntry,
  ClipboardPreviewPayload,
} from "@/commands";
import AssetImage from "@/components/AssetImage";
import ReceivedMeta from "@/components/ReceivedMeta";
import VirtuosoScroller, {
  type VirtuosoScrollerChildrenProps,
} from "@/components/VirtuosoScroller";
import { cn } from "@/utils/cn";
import { sanitizeCodeHtml } from "@/utils/codeHtml";
import { formatBytes, formatCopyTime } from "@/utils/format";
import { isMac } from "@/utils/is";
import { buildTextPreviewRows, looksLikeCode } from "../text";

export interface PreviewContentProps {
  /** The payload is on its way: show stand-in lines instead of the empty state. */
  loading?: boolean;
  payload: ClipboardPreviewPayload | null;
}

export interface PreviewHeaderProps {
  /** The payload is on its way: stand-in bars instead of the title. */
  loading?: boolean;
  payload: ClipboardPreviewPayload | null;
}

interface PayloadViewerProps {
  payload: ClipboardPreviewPayload;
}

interface FilePreviewRowProps {
  file: ClipboardPreviewFileEntry;
}

const TEXT_VIRTUOSO_COMPONENTS = {
  Footer: PreviewTextPadding,
  Header: PreviewTextPadding,
};

const FILES_VIRTUOSO_COMPONENTS = {
  Footer: PreviewFilesPadding,
  Header: PreviewFilesPadding,
};

/**
 * Metadata area at the top of the Content Viewer.
 */
export const PreviewHeader: FC<PreviewHeaderProps> = (props) => {
  const { loading = false, payload } = props;
  const { t, i18n } = useTranslation("preview");

  if (!payload && loading) {
    return (
      <div
        aria-busy="true"
        className="flex h-12 shrink-0 flex-col justify-center gap-1.5 border-ant-split border-b px-4"
        role="status"
      >
        <span className="sr-only">{t("title.loading")}</span>
        <span className="shelf-skeleton h-3.5 w-40 rounded-1 bg-ant-fill-secondary" />
        <span className="shelf-skeleton h-2.5 w-24 rounded-1 bg-ant-fill-tertiary" />
      </div>
    );
  }

  // Nothing to describe (the item is gone): the body shows the empty state on its own.
  if (!payload) return null;

  const title = previewTitle(t, payload);
  const { meta, copiedAt } = previewMeta(t, payload, i18n.language);
  const from = payload.sourceDeviceName
    ? t("receivedFrom", { name: payload.sourceDeviceName })
    : void 0;

  return (
    <div className="flex h-12 shrink-0 items-center justify-between gap-3 border-ant-split border-b px-4">
      <div className="min-w-0">
        <div className="truncate font-medium text-sm">{title}</div>
        <div className="text-ant-secondary text-xs">
          <ReceivedMeta copiedAt={copiedAt} from={from} meta={meta} />
        </div>
      </div>

      {payload.kind === "text" && (
        <span className="shrink-0 text-ant-secondary text-xs">
          {t("editHint", { shortcut: isMac ? "⌘E" : "Ctrl+E" })}
        </span>
      )}
    </div>
  );
};

/**
 * Dispatches to the basic viewer of the payload kind.
 */
export const PreviewContent: FC<PreviewContentProps> = (props) => {
  const { loading = false, payload } = props;
  const { t } = useTranslation("preview");

  if (!payload && loading) {
    return (
      <div aria-hidden="true" className="flex flex-col gap-2.5 px-4 py-4">
        <span className="shelf-skeleton h-3 w-11/12 rounded-1 bg-ant-fill-tertiary" />
        <span className="shelf-skeleton h-3 w-9/12 rounded-1 bg-ant-fill-tertiary" />
        <span className="shelf-skeleton h-3 w-10/12 rounded-1 bg-ant-fill-tertiary" />
      </div>
    );
  }

  if (!payload) {
    return (
      <div className="flex min-h-24 items-center justify-center">
        <Empty
          description={t("empty.content")}
          image={Empty.PRESENTED_IMAGE_SIMPLE}
        />
      </div>
    );
  }

  if (payload.kind === "image") return <ImageViewer payload={payload} />;

  if (payload.kind === "files") return <FilesViewer payload={payload} />;

  return <TextViewer payload={payload} />;
};

/**
 * Text preview: all text content shows as plain-text virtual rows, so long HTML / RTF never
 * builds a big DOM.
 */
const TextViewer: FC<PayloadViewerProps> = (props) => {
  const { payload } = props;
  const { t } = useTranslation("preview");
  const text = payload.text ?? "";
  const codeLines = payload.codeLines;
  // Colored code first (Rust colors the start of a long text), then the rest as plain rows.
  const codeRows = useMemo(() => {
    return (codeLines ?? []).map(sanitizeCodeHtml);
  }, [codeLines]);
  const rows = useMemo(() => {
    if (codeRows.length === 0) return buildTextPreviewRows(text);

    const rest = text.split("\n").slice(codeRows.length).join("\n");
    return rest.length > 0 ? buildTextPreviewRows(rest) : [];
  }, [codeRows, text]);
  const isCode = useMemo(() => {
    return codeRows.length > 0 || looksLikeCode(text);
  }, [codeRows, text]);

  if (text.length === 0) {
    return (
      <div className="flex min-h-24 items-center justify-center">
        <Empty
          description={t("empty.text")}
          image={Empty.PRESENTED_IMAGE_SIMPLE}
        />
      </div>
    );
  }

  return <VirtuosoScroller>{renderTextVirtuoso}</VirtuosoScroller>;

  function renderTextVirtuoso(props: VirtuosoScrollerChildrenProps) {
    const { scrollerRef } = props;

    return (
      <Virtuoso
        components={TEXT_VIRTUOSO_COMPONENTS}
        computeItemKey={computeTextRowKey}
        itemContent={renderTextRow}
        scrollerRef={scrollerRef}
        totalCount={codeRows.length + rows.length}
      />
    );
  }

  function computeTextRowKey(index: number) {
    return index;
  }

  function renderTextRow(index: number) {
    const codeRow = codeRows[index];
    if (codeRow !== void 0) {
      return (
        <div
          className="code-lines min-h-5.5 whitespace-pre-wrap break-words px-4 font-mono text-xs leading-5.5"
          // Rust-made spans, sanitized to `<span class>` only.
          dangerouslySetInnerHTML={{ __html: codeRow || " " }}
        />
      );
    }

    const row = rows[index - codeRows.length] ?? "";

    return (
      <div
        className={cn(
          "min-h-5.5 whitespace-pre-wrap break-words px-4 leading-5.5",
          {
            "font-mono text-xs": isCode,
            "text-sm": !isCode,
          },
        )}
      >
        {row.length === 0 ? " " : row}
      </div>
    );
  }
};

/**
 * Image preview: renders the original path, an empty state when missing.
 */
const ImageViewer: FC<PayloadViewerProps> = (props) => {
  const { payload } = props;
  const { t } = useTranslation("preview");
  const imageWidth = payload.imageWidth ?? void 0;
  const imageHeight = payload.imageHeight ?? void 0;

  if (!payload.imagePath || !payload.imageExists) {
    return (
      <div className="flex min-h-24 items-center justify-center">
        <Empty
          description={t("empty.imageMissing")}
          image={Empty.PRESENTED_IMAGE_SIMPLE}
        />
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 items-center justify-center p-4">
      <AssetImage
        alt={t("image.alt")}
        className="h-auto max-h-full max-w-full object-contain"
        draggable={false}
        height={imageHeight}
        src={payload.imagePath}
        width={imageWidth}
      />
    </div>
  );
};

/**
 * Files preview: a virtual list of paths, names, existence and basic size.
 */
const FilesViewer: FC<PayloadViewerProps> = (props) => {
  const { payload } = props;
  const { t } = useTranslation("preview");

  if (payload.files.length === 0) {
    return (
      <div className="flex min-h-24 items-center justify-center">
        <Empty
          description={t("empty.files")}
          image={Empty.PRESENTED_IMAGE_SIMPLE}
        />
      </div>
    );
  }

  return <VirtuosoScroller>{renderFilesVirtuoso}</VirtuosoScroller>;

  function renderFilesVirtuoso(props: VirtuosoScrollerChildrenProps) {
    const { scrollerRef } = props;
    const components =
      payload.totalFiles > payload.files.length
        ? {
            Footer: renderFilesFooter,
            Header: PreviewFilesPadding,
          }
        : FILES_VIRTUOSO_COMPONENTS;

    return (
      <Virtuoso
        components={components}
        computeItemKey={computeFileRowKey}
        itemContent={renderFileRow}
        scrollerRef={scrollerRef}
        totalCount={payload.files.length}
      />
    );
  }

  function computeFileRowKey(index: number) {
    return payload.files[index]?.path ?? index;
  }

  function renderFileRow(index: number) {
    const file = payload.files[index];
    if (!file) return <div className="h-10" />;

    return (
      <div className="px-2">
        <FilePreviewRow file={file} />
      </div>
    );
  }

  function renderFilesFooter() {
    return (
      <div className="px-4 py-2 text-ant-secondary text-xs">
        {t("file.shownCount", {
          shown: payload.files.length,
          total: payload.totalFiles,
        })}
      </div>
    );
  }
};

/**
 * Top and bottom padding of the virtual text list.
 */
function PreviewTextPadding() {
  return <div className="h-4" />;
}

/**
 * Top padding of the virtual file list.
 */
function PreviewFilesPadding() {
  return <div className="h-2" />;
}

/**
 * One row of the files viewer.
 */
const FilePreviewRow: FC<FilePreviewRowProps> = (props) => {
  const { file } = props;
  const { t, i18n } = useTranslation("preview");
  const kindLabel = file.isDir ? t("file.folder") : t("file.item");
  const sizeLabel =
    file.isDir || file.size === null
      ? kindLabel
      : formatBytes(file.size, i18n.language);

  return (
    <div
      className={cn(
        "flex min-h-10 items-center gap-2 rounded-1.5 px-2 py-1.5",
        { "opacity-50": !file.exists },
      )}
      title={file.path}
    >
      {file.iconPath ? (
        <AssetImage className="size-6 shrink-0" src={file.iconPath} />
      ) : (
        <i
          aria-hidden
          className="i-lucide:file size-5 shrink-0 text-ant-secondary"
        />
      )}

      <div className="min-w-0 flex-1">
        <div
          className={cn("truncate text-xs", {
            "line-through": !file.exists,
          })}
        >
          {file.name}
        </div>
        <div className="truncate text-ant-secondary text-xs">
          {file.exists ? file.path : t("file.missingPath")}
        </div>
      </div>

      <span className="shrink-0 text-ant-secondary text-xs">{sizeLabel}</span>
    </div>
  );
};

/**
 * Builds the Content Viewer title: what the item is, or the first file's name.
 */
function previewTitle(
  t: TFunction<"preview">,
  payload: ClipboardPreviewPayload,
) {
  if (payload.kind === "files") {
    const [first] = payload.files;
    if (!first) return t("title.files", { count: payload.totalFiles });
    if (payload.totalFiles <= 1) return first.name;

    return t("title.filesMore", {
      count: payload.totalFiles - 1,
      name: first.name,
    });
  }

  if (payload.kind === "image") {
    return t("title.image");
  }

  if (payload.subKind === "html" || payload.subKind === "rtf") {
    return payload.subKind.toUpperCase();
  }

  if (payload.codeLanguageName) {
    return t("clipboard:types.codeIn", {
      language: payload.codeLanguageName,
    });
  }

  return t(`clipboard:types.${payload.subKind ?? payload.kind}`);
}

/**
 * Adds the copy date and time after the content metadata.
 */
function previewMeta(
  t: TFunction<"preview">,
  payload: ClipboardPreviewPayload,
  locale: string,
) {
  const meta = previewContentMeta(t, payload, locale);
  const time = formatCopyTime(payload.createdAt, locale);

  return { copiedAt: time ? t("copiedAt", { time }) : void 0, meta };
}

/**
 * Describes the dimensions, size or length of the preview contents.
 */
function previewContentMeta(
  t: TFunction<"preview">,
  payload: ClipboardPreviewPayload,
  locale: string,
) {
  if (payload.kind === "files") {
    const count = t("meta.files", { count: payload.totalFiles });
    // A total only when every file is loaded and sized: a folder or a cut list would make it lie.
    const sizes = payload.files.map((file) => {
      return file.isDir ? null : file.size;
    });
    const complete =
      payload.files.length === payload.totalFiles &&
      sizes.every((size) => {
        return size !== null;
      });
    if (!complete) return count;

    const fileBytes = sizes.reduce<number>((sum, size) => {
      return sum + (size ?? 0);
    }, 0);

    return `${count} · ${formatBytes(fileBytes, locale)}`;
  }

  if (payload.kind === "image") {
    const dimensions =
      payload.imageWidth && payload.imageHeight
        ? `${payload.imageWidth} × ${payload.imageHeight}`
        : t("meta.unknownSize");
    const size =
      payload.size === null ? "" : ` · ${formatBytes(payload.size, locale)}`;

    return `${dimensions}${size}`;
  }

  return t("meta.characters", {
    count: payload.size ?? payload.text?.length ?? 0,
  });
}
