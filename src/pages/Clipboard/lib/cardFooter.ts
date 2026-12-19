import type { TFunction } from "i18next";
import type { ClipboardItem } from "@/types/clipboard";
import type { CardShape } from "./cardShape";

/**
 * Returns only metadata specific to the card's shape, or null when it has no footer.
 */
export function cardFooter(
  item: ClipboardItem,
  shape: CardShape,
  t: TFunction<"clipboard">,
  locale: string,
): string | null {
  switch (shape.kind) {
    case "image":
      return item.width && item.height
        ? `${item.width} × ${item.height}`
        : null;
    case "files": {
      const entries = item.fileEntries ?? [];
      if (entries.length > 1)
        return t("shelf.files", { count: entries.length });

      const [file] = entries;
      if (!file) return null;
      if (file.isDir) return t("card.folder");
      if (!file.exists) return t("card.missing");

      const extensionStart = file.name.lastIndexOf(".");
      return extensionStart > 0
        ? file.name.slice(extensionStart + 1).toUpperCase() || null
        : null;
    }
    case "code":
      return item.codeLanguageName ?? null;
    case "secret":
      return t("card.sensitive");
    case "iban": {
      if (typeof Intl.DisplayNames !== "function") return "IBAN";

      const country = new Intl.DisplayNames(locale, {
        fallback: "none",
        type: "region",
      }).of(shape.countryCode);

      return country ? t("card.iban", { country }) : "IBAN";
    }
    case "amount": {
      if (typeof Intl.DisplayNames !== "function") return shape.currency;

      const name = new Intl.DisplayNames(locale, {
        fallback: "none",
        type: "currency",
      }).of(shape.currency);
      if (!name) return shape.currency;

      // Italian names are lowercase ("euro"); footers start with a capital.
      return name.charAt(0).toLocaleUpperCase(locale) + name.slice(1);
    }
    case "table":
      return t("card.tableColumns", { count: shape.columns });
    case "text": {
      const isRichText = item.subKind === "rtf" || item.subKind === "html";
      const type = isRichText ? t(`types.${item.subKind}`) : null;
      if (shape.tier !== "long") return type;

      const count = item.size ?? item.summary?.length ?? 0;
      const characters = t("shelf.characters", {
        count,
        formatParams: { count: { useGrouping: "always" } },
      });

      return type ? `${type} · ${characters}` : characters;
    }
    default:
      return null;
  }
}
