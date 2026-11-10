import type { ClipboardKind, ClipboardTypeFilter } from "@/types/clipboard";

interface TypeFilterOption {
  value: ClipboardTypeFilter;
  icon: string;
}

/**
 * Type chips offered by the search bar filter, in menu order.
 */
export const TYPE_FILTER_OPTIONS: TypeFilterOption[] = [
  { icon: "i-lets-icons:file-dock", value: "text" },
  { icon: "i-lucide:link", value: "link" },
  { icon: "i-lets-icons:img-box", value: "image" },
  { icon: "i-lets-icons:folder-file-alt", value: "files" },
  { icon: "i-lucide:palette", value: "color" },
];

/**
 * Item kind a type chip belongs to; links and colors are text items.
 */
export function typeFilterKind(value: ClipboardTypeFilter): ClipboardKind {
  if (value === "image" || value === "files") return value;

  return "text";
}
