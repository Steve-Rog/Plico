import { theme as antdTheme } from "antd";
import type { Preset } from "unocss";

/**
 * UnoCSS preset: adds the antd v6 color tokens to `theme.colors` with the `ant-*` prefix.
 *
 * Only color tokens are registered: semantic `color*` ones are written `text-ant-secondary` /
 * `bg-ant-container`, the palette `bg-ant-blue-1`. UnoCSS only generates CSS for classes that are
 * used,
 * so registering the full color table does not grow the final styles.
 */
export interface PresetAntdColorsOptions {
  /** CSS variable prefix, default `"ant"`; must match antd's `getPrefixCls()`. */
  antPrefix?: string;
}

type ColorMap = Record<string, string>;

const PALETTE_RE = /^([a-z]+)-(\d{1,2})$/;
const COLOR_PREFIX_ALIASES = ["bg-", "text-", "border-", "fill-"] as const;

/**
 * Converts an antd token key: `colorTextSecondary` -> `color-text-secondary`.
 */
const kebab = (value: string): string => {
  return value.replace(/([a-z0-9])([A-Z])/g, "$1-$2").toLowerCase();
};

/**
 * Collects the antd color tokens into the flat structure UnoCSS `theme.colors` takes.
 */
const collectAntdColors = (antPrefix: string): ColorMap => {
  const colors: ColorMap = {};

  for (const key of Object.keys(antdTheme.getDesignToken())) {
    if (/^color[A-Z]/.test(key)) {
      const short = kebab(key.slice("color".length));
      const cssVariable = `var(--${antPrefix}-color-${short})`;
      colors[`ant-${short}`] = cssVariable;

      for (const prefix of COLOR_PREFIX_ALIASES) {
        if (!short.startsWith(prefix)) continue;

        colors[`ant-${short.slice(prefix.length)}`] ??= cssVariable;
      }
      continue;
    }

    const paletteMatch = PALETTE_RE.exec(key);
    if (!paletteMatch) continue;

    const [, palette, step] = paletteMatch;
    colors[`ant-${palette}-${step}`] = `var(--${antPrefix}-${key})`;
  }

  return colors;
};

/**
 * Creates the antd color preset.
 */
export const presetAntdColors = (
  options: PresetAntdColorsOptions = {},
): Preset => {
  const antPrefix = options.antPrefix ?? "ant";
  const colors = collectAntdColors(antPrefix);

  return {
    extendTheme: (theme: { colors?: ColorMap }) => {
      theme.colors = {
        ...theme.colors,
        ...colors,
      };
    },
    name: "preset-antd-colors",
  };
};

export default presetAntdColors;
