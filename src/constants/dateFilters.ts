/* @unocss-include */
import type { ClipboardDateFilter } from "@/types/clipboard";

export interface DateFilterOption {
  value: ClipboardDateFilter;
  icon: string;
}

/**
 * Date chips offered by the search bar filter, in menu order. The values are the wire names of
 * Rust `ClipboardDateFilter`.
 */
export const DATE_FILTER_OPTIONS: DateFilterOption[] = [
  { icon: "i-lucide:calendar-check", value: "today" },
  { icon: "i-lucide:calendar-minus", value: "yesterday" },
  { icon: "i-lucide:calendar-range", value: "last7Days" },
  { icon: "i-lucide:calendar-days", value: "last30Days" },
];
