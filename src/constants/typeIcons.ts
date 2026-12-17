/**
 * Glyph per content type (code first, then `subKind ?? kind`), for places without a picture:
 * Paste Stack rows and the card header tile of an app without an icon. Unknown types use `text`.
 */
export const TYPE_ICONS: Record<string, string> = {
  code: "i-lucide:code",
  color: "i-lucide:palette",
  email: "i-lucide:mail",
  files: "i-lets-icons:folder-file-alt",
  html: "i-lets-icons:file-dock",
  image: "i-lets-icons:img-box",
  path: "i-lucide:folder",
  rtf: "i-lets-icons:file-dock",
  text: "i-lets-icons:file-dock",
  url: "i-lucide:link",
};
