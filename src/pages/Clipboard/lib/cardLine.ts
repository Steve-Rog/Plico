import type { TFunction } from "i18next";
import type { ClipboardItem } from "@/types/clipboard";
import {
  type CardShape,
  formatAmount,
  formatCalcResult,
  formatCardDate,
} from "./cardShape";
import { describeColor } from "./colorName";
import { emailIdentity } from "./emailIdentity";
import { linkParts } from "./linkPath";
import { splitPath } from "./pathParts";

export interface CardLine {
  /** First line of the row. */
  text: string;
  /** Shape-specific second-line detail; when absent the row uses `cardFooter`. */
  detail?: string;
  /** Monospace first line (code, secrets). */
  mono?: boolean;
}

/**
 * Condenses a shelf card's body for the Paste Stack row.
 */
export function cardLine(
  item: ClipboardItem,
  shape: CardShape,
  t: TFunction<"clipboard">,
  locale: string,
  isMac: boolean,
  now: Date,
): CardLine {
  const summary = item.summary ?? "";

  switch (shape.kind) {
    case "image":
      return { text: t("types.image") };
    case "files": {
      const names = (item.fileEntries ?? []).map((entry) => {
        return entry.name;
      });

      return { text: names.join(", ") };
    }
    case "secret":
      return { mono: true, text: summary };
    case "code": {
      const firstLine = summary.split(/\r?\n/).find((line) => {
        return line.trim();
      });

      return { mono: true, text: firstLine?.trim() ?? "" };
    }
    case "color": {
      const color = item.colorPreview && describeColor(item.colorPreview);

      return {
        text: color
          ? `${t(`colorNames.${color.name}`)} · ${color.hex}`
          : summary,
      };
    }
    case "link": {
      const { host, path } = linkParts(summary);
      const { title, siteName } = item.linkPreview ?? {};

      return title
        ? { detail: siteName || host, text: title }
        : { text: host ? host + path : summary };
    }
    case "email": {
      const { name } = emailIdentity(summary);

      return name ? { detail: summary, text: name } : { text: summary };
    }
    case "path": {
      const { name, parent } = splitPath(summary, isMac);

      return { detail: parent, text: name };
    }
    case "ticket": {
      const { detail, number, project } = shape.ticket;

      return { detail: detail ?? void 0, text: `${project}-${number}` };
    }
    case "number":
    case "phone":
    case "iban":
      return { text: shape.formatted };
    case "date": {
      const { day, time, relative } = formatCardDate(shape, locale, now);

      return {
        detail: relative,
        text: time === null ? day : `${day} · ${time}`,
      };
    }
    case "amount":
      return { text: formatAmount(shape, locale) };
    case "calc":
      return {
        text: `${summary.trim()} = ${formatCalcResult(shape.result, locale)}`,
      };
    case "table":
      return { text: shape.rows[0]?.join(" · ") ?? "" };
    case "emoji":
      return { text: summary.trim() };
    case "text":
      return { text: summary.replace(/\s+/g, " ").trim() };
  }
}
