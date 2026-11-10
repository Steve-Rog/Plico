import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

/**
 * Header colors used when an app icon gives no usable color (or there is no source app).
 * Deep, saturated tones so white header text always stays readable.
 */
const FALLBACK_PALETTE = [
  "#5856d6",
  "#0a6cd6",
  "#1d8aa3",
  "#2e9b4f",
  "#c77c0a",
  "#d1453b",
  "#9b4dca",
  "#5f6b7a",
];

const cache = new Map<string, string>();

/**
 * Paste-style card header color: the dominant color of the source app's icon.
 * Computed once per icon on a tiny canvas and cached for the whole session.
 */
export const useAppColor = (iconPath?: string | null, appName?: string) => {
  const key = iconPath || appName || "";
  const [color, setColor] = useState(
    () => cache.get(key) ?? fallbackColor(key),
  );

  useEffect(() => {
    const cached = cache.get(key);
    if (cached) {
      setColor(cached);

      return;
    }

    if (!iconPath) {
      const fallback = fallbackColor(key);
      cache.set(key, fallback);
      setColor(fallback);

      return;
    }

    let cancelled = false;
    const image = new Image();
    image.crossOrigin = "anonymous";
    image.onload = () => {
      const result = dominantColor(image) ?? fallbackColor(key);
      cache.set(key, result);
      if (!cancelled) setColor(result);
    };
    image.onerror = () => {
      const fallback = fallbackColor(key);
      cache.set(key, fallback);
      if (!cancelled) setColor(fallback);
    };
    image.src = convertFileSrc(iconPath);

    return () => {
      cancelled = true;
    };
  }, [iconPath, key]);

  return color;
};

function fallbackColor(seed: string) {
  let hash = 0;
  for (const char of seed) hash = (hash * 31 + char.charCodeAt(0)) | 0;

  return FALLBACK_PALETTE[Math.abs(hash) % FALLBACK_PALETTE.length];
}

/**
 * Picks the most common saturated hue in the icon (12 hue buckets), averages its pixels,
 * then darkens it enough for white text. Returns null for grey / unreadable icons.
 */
function dominantColor(image: HTMLImageElement): string | null {
  const size = 24;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context) return null;

  let data: Uint8ClampedArray;
  try {
    context.drawImage(image, 0, 0, size, size);
    data = context.getImageData(0, 0, size, size).data;
  } catch {
    // Tainted canvas (no CORS on the asset protocol): fall back to the name color.
    return null;
  }

  const buckets = Array.from({ length: 12 }, () => {
    return { b: 0, g: 0, n: 0, r: 0 };
  });
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 160) continue;
    const [h, s, l] = rgbToHsl(data[i], data[i + 1], data[i + 2]);
    if (s < 0.3 || l < 0.12 || l > 0.9) continue;
    const bucket = buckets[Math.floor(h * 12) % 12];
    bucket.r += data[i];
    bucket.g += data[i + 1];
    bucket.b += data[i + 2];
    bucket.n += 1;
  }

  const best = buckets.reduce((a, b) => {
    return b.n > a.n ? b : a;
  });
  if (best.n < 6) return null;

  const [h, s, l] = rgbToHsl(best.r / best.n, best.g / best.n, best.b / best.n);

  return `hsl(${Math.round(h * 360)} ${Math.round(Math.min(s, 0.8) * 100)}% ${Math.round(Math.min(l, 0.42) * 100)}%)`;
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];

  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;

  return [h / 6, s, l];
}
