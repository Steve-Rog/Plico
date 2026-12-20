import { ACHROMATIC_COLORS, CHROMATIC_COLORS } from "@/constants/colorNames";
import { cssColorToRgba, hexToRgb, linearSrgb } from "@/utils/color";

type ColorName = keyof typeof ACHROMATIC_COLORS | keyof typeof CHROMATIC_COLORS;
type Lab = [lightness: number, a: number, b: number];

/**
 * Converts sRGB to CIELAB with the D65 reference white.
 */
function toLab(r: number, g: number, b: number): Lab {
  const red = linearSrgb(r);
  const green = linearSrgb(g);
  const blue = linearSrgb(b);
  const x = (0.4124564 * red + 0.3575761 * green + 0.1804375 * blue) / 0.95047;
  const y = 0.2126729 * red + 0.7151522 * green + 0.072175 * blue;
  const z = (0.0193339 * red + 0.119192 * green + 0.9503041 * blue) / 1.08883;
  const [fx, fy, fz] = [x, y, z].map((value) => {
    const delta = 6 / 29;

    return value > delta ** 3
      ? Math.cbrt(value)
      : value / (3 * delta ** 2) + 4 / 29;
  });

  return [116 * fy - 16, 500 * (fx - fy), 200 * (fy - fz)];
}

/**
 * Converts the fixed swatches once so card renders only convert the input color.
 */
function paletteLab(colors: Partial<Record<ColorName, string>>) {
  return Object.entries(colors).map(([name, hex]) => {
    return { lab: toLab(...hexToRgb(hex)), name: name as ColorName };
  });
}

const achromatic = paletteLab(ACHROMATIC_COLORS);
const palette = [...achromatic, ...paletteLab(CHROMATIC_COLORS)];

/**
 * Finds the nearest named swatch by CIE76 distance, with a neutral palette for low chroma.
 */
export function nearestColorName(r: number, g: number, b: number): ColorName {
  const [lightness, a, labB] = toLab(r, g, b);
  const candidates = Math.hypot(a, labB) < 8 ? achromatic : palette;
  let nearest: ColorName = "black";
  let bestDistance = Number.POSITIVE_INFINITY;

  for (const {
    lab: [candidateL, candidateA, candidateB],
    name,
  } of candidates) {
    const distance =
      (lightness - candidateL) ** 2 +
      (a - candidateA) ** 2 +
      (labB - candidateB) ** 2;
    if (distance < bestDistance) {
      nearest = name;
      bestDistance = distance;
    }
  }

  return nearest;
}

/**
 * Describes a solid CSS color. Pass parsed channels when the swatch also needs them for contrast.
 */
export function describeColor(
  color: string,
  rgba = cssColorToRgba(color),
): { name: ColorName; hex: string; value: string } | null {
  if (!rgba) return null;

  const [r, g, b, alpha] = rgba;
  const channels = [r, g, b]
    .map((channel) => {
      return channel.toString(16).padStart(2, "0").toUpperCase();
    })
    .join("");
  const hex = `#${channels}`;
  const opacity = alpha < 1 ? ` · ${Math.round(alpha * 100)} %` : "";

  return {
    hex,
    name: nearestColorName(r, g, b),
    value: `${hex} · rgb(${r} ${g} ${b})${opacity}`,
  };
}
