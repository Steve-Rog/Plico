/**
 * Formats a byte count as compact text (`512 B`, `1.5 KB`, `12 MB`): one decimal below 10 of a
 * unit, none above. `locale` picks the decimal mark (`1,5 KB` in Italian); no digit grouping.
 */
export const formatBytes = (bytes: number, locale = "en-US") => {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let size = bytes;
  let unitIndex = 0;

  while (size >= 1024 && unitIndex < units.length - 1) {
    size /= 1024;
    unitIndex += 1;
  }

  const digits = unitIndex === 0 || size >= 10 ? 0 : 1;

  const number = new Intl.NumberFormat(locale, {
    maximumFractionDigits: digits,
    minimumFractionDigits: digits,
    useGrouping: false,
  }).format(size);

  return `${number} ${units[unitIndex]}`;
};
