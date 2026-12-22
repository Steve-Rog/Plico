/**
 * Plico identity colors, from `branding/plico/tokens/palette.json` (source of truth). Used for the
 * Ant Design theme tokens; components keep using the antd token classes.
 */
export const PLICO_COLORS = {
  accentLight: "#AD3D26",
  coral: "#FF9563",
  graphite: "#202126",
  ink: "#141519",
  mutedDark: "#B8B5B2",
  mutedLight: "#68615C",
  paper: "#F6F3EF",
  slate: "#292A30",
  stone: "#E6E0DA",
  white: "#FFFFFF",
} as const;

export const PLICO_FONT_FAMILY =
  'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';

/**
 * Card header color per content type (`subKind ?? kind`), so types are told apart at a glance.
 * All keep white text at WCAG AA (≥ 4.5:1); none is coral, which marks the selection.
 */
export const TYPE_HEADER_COLORS: Record<string, string> = {
  code: "#4A5568",
  color: "#2F7D3A",
  email: "#0E7499",
  files: "#A8641A",
  html: "#2563C9",
  image: "#C0386B",
  path: "#7A6018",
  rtf: "#6D4FC2",
  text: "#4F5BD5",
  url: "#1F8070",
};

/**
 * Colors of ticket projects (`SK`, `OPS`): each project always gets the same one. Same rules as
 * the type colors; the plain-text color is left out, so a ticket never looks like other text.
 */
export const PROJECT_COLORS = [
  "#2563C9",
  "#1F8070",
  "#A8641A",
  "#C0386B",
  "#6D4FC2",
  "#2F7D3A",
  "#0E7499",
  "#963FA8",
  "#5C7414",
] as const;
