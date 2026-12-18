/**
 * Formats a byte count as compact text (`512 B`, `1.5 KB`, `12 MB`): one decimal below 10 of a
 * unit, none above. The unit and decimals are picked after rounding, so a value just under a
 * step reads `10 KB` and `1.0 MB`, never `10.0 KB` or `1024 KB`. `locale` picks the decimal mark
 * (`1,5 KB` in Italian); no digit grouping.
 */
export const formatBytes = (bytes: number, locale = "en-US") => {
  const units = ["B", "KB", "MB", "GB", "TB"];
  const lastUnit = units.length - 1;
  let size = bytes;
  let unitIndex = 0;

  while (size >= 1024 && unitIndex < lastUnit) {
    size /= 1024;
    unitIndex += 1;
  }

  if (unitIndex > 0 && unitIndex < lastUnit && Math.round(size) >= 1024) {
    size /= 1024;
    unitIndex += 1;
  }

  const digits = unitIndex === 0 || Math.round(size * 10) / 10 >= 10 ? 0 : 1;

  const number = new Intl.NumberFormat(locale, {
    maximumFractionDigits: digits,
    minimumFractionDigits: digits,
    useGrouping: false,
  }).format(size);

  return `${number} ${units[unitIndex]}`;
};

/**
 * Formats the copy timestamp in the user's locale and local time zone.
 */
export function formatCopyTime(iso: string, locale: string): string | null {
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return null;

  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(time);
}
