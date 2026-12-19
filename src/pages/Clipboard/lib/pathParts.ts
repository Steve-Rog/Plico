const MAX_PARENT_CHARS = 40;

/**
 * Splits a copied path for display without changing its separators or accessing the file.
 */
export function splitPath(text: string, isMac: boolean) {
  const path = text.trim();
  const endsWithSeparator = /[/\\]$/.test(path);

  if (/^(?:[a-z]:)?[/\\]+$/i.test(path)) {
    return { isFolder: true, name: path, parent: "" };
  }

  const trimmed = path.replace(/[/\\]+$/, "");
  const separator = Math.max(
    trimmed.lastIndexOf("/"),
    trimmed.lastIndexOf("\\"),
  );
  const name = trimmed.slice(separator + 1);
  let parent = trimmed.slice(0, Math.max(0, separator));

  // Preserve the separator when the parent is the filesystem or drive root.
  if (separator === 0 || /^[a-z]:$/i.test(parent)) {
    parent = trimmed.slice(0, separator + 1);
  }

  if (isMac) {
    parent = parent.replace(/^\/Users\/[^/]+(?=\/|$)/, "~");
  }

  const chars = [...parent];
  if (chars.length > MAX_PARENT_CHARS) {
    parent = `…${chars.slice(1 - MAX_PARENT_CHARS).join("")}`;
  }

  return { isFolder: endsWithSeparator || !name.includes("."), name, parent };
}
