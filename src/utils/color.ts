import { PLICO_COLORS } from "@/constants/brand";

type Rgb = [red: number, green: number, blue: number];
type Rgba = [...Rgb, alpha: number];

let context: CanvasRenderingContext2D | null = null;

/**
 * Uses the browser's CSS parser and converts a solid color to 8-bit sRGB channels.
 * Gradients and values the webview cannot parse return null.
 */
export function cssColorToRgba(value: string): Rgba | null {
  // A detached canvas resolves `currentColor` to black, which is not the copied color.
  if (/currentcolor/i.test(value)) return null;

  if (!context) {
    const canvas = document.createElement("canvas");
    canvas.width = 1;
    canvas.height = 1;
    context = canvas.getContext("2d", { willReadFrequently: true });
  }
  if (!context) return null;

  // A rejected assignment keeps the old style. Use two sentinels so either
  // sentinel is still valid as an input color.
  context.fillStyle = "#000000";
  context.fillStyle = value;
  if (context.fillStyle === "#000000") {
    context.fillStyle = "#ffffff";
    context.fillStyle = value;
    if (context.fillStyle === "#ffffff") return null;
  }

  const normalized = context.fillStyle;
  if (normalized.startsWith("#")) return [...hexToRgb(normalized), 1];

  // Canvas serializes translucent sRGB as rgba(). Read the original channels
  // before drawing to avoid rounding from a premultiplied pixel.
  const legacy = /^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/.exec(
    normalized,
  );
  if (legacy) {
    return [
      Number(legacy[1]),
      Number(legacy[2]),
      Number(legacy[3]),
      Number(legacy[4]),
    ];
  }

  // Other color spaces (oklch, lab, display-p3) are serialized as written: read the
  // drawn pixel, which the canvas clamps to sRGB.
  context.clearRect(0, 0, 1, 1);
  context.fillRect(0, 0, 1, 1);

  const [r, g, b, alpha] = context.getImageData(0, 0, 1, 1).data;

  return [r, g, b, alpha / 255];
}

/**
 * Decodes a six-digit CSS hex color.
 */
export function hexToRgb(hex: string): Rgb {
  const packed = Number.parseInt(hex.slice(1), 16);

  return [(packed >> 16) & 255, (packed >> 8) & 255, packed & 255];
}

/**
 * Removes the sRGB transfer curve from an eight-bit channel.
 */
export function linearSrgb(channel: number): number {
  const encoded = channel / 255;

  return encoded <= 0.04045
    ? encoded / 12.92
    : ((encoded + 0.055) / 1.055) ** 2.4;
}

/**
 * Computes WCAG relative luminance from sRGB.
 */
function luminance([r, g, b]: Rgb): number {
  return (
    0.2126 * linearSrgb(r) + 0.7152 * linearSrgb(g) + 0.0722 * linearSrgb(b)
  );
}

const inkLuminance = luminance(hexToRgb(PLICO_COLORS.ink));

/**
 * Chooses the higher-contrast text on the visible swatch, including its backdrop.
 */
export function swatchTextColor([r, g, b, alpha]: Rgba, backdrop: Rgb) {
  const swatch = luminance([
    r * alpha + backdrop[0] * (1 - alpha),
    g * alpha + backdrop[1] * (1 - alpha),
    b * alpha + backdrop[2] * (1 - alpha),
  ]);
  const inkContrast =
    (Math.max(inkLuminance, swatch) + 0.05) /
    (Math.min(inkLuminance, swatch) + 0.05);
  const whiteContrast = 1.05 / (swatch + 0.05);

  return inkContrast >= whiteContrast ? PLICO_COLORS.ink : PLICO_COLORS.white;
}
