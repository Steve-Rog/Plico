/** Bidi controls that can visually reorder a line (LRM, RLM, embeddings, overrides, isolates). */
const BIDI_CONTROLS = /[\u200E\u200F\u202A-\u202E\u2066-\u2069]/g;

/**
 * Decodes the percent-escapes of a URL path for display, keeping the raw text when they are
 * malformed. Bidi controls are removed, so `%E2%80%AEfdp.exe` cannot pass for `exe.pdf`.
 */
export function decodeLinkPath(path: string) {
  let decoded = path;

  try {
    decoded = decodeURI(path);
  } catch {
    // Malformed escapes: show the path as copied.
  }

  return decoded.replace(BIDI_CONTROLS, "");
}

/**
 * Extracts the visible URL fields without looking up or opening the copied link.
 */
export function linkParts(text: string) {
  const value = text.trim();

  try {
    const url = new URL(/^www\./i.test(value) ? `https://${value}` : value);
    const path = url.pathname === "/" ? url.search : url.pathname + url.search;

    // The host stays in punycode so look-alike domains cannot pass for real ones.
    return {
      host: url.hostname.replace(/^www\./, ""),
      path: decodeLinkPath(path),
    };
  } catch {
    // The summary may end in the middle of a URL.
    return { host: "", path: value };
  }
}
