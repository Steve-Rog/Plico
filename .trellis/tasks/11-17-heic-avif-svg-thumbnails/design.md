# Design: HEIC / AVIF / SVG file thumbnails

## Shape

`file_thumbnail.rs` keeps one entry point (`ensure`) and one cache. The decode step becomes a small
dispatch by format:

| Source | macOS | Windows |
|---|---|---|
| png jpg gif webp bmp ico tif (today) | `image` crate | `image` crate |
| svg | `resvg` (Rust) | `resvg` (Rust) |
| heic heif avif | ImageIO | not supported → icon (TODO: WIC, follow-up) |

`is_supported(path)` becomes per-platform (`cfg`), so OCR / trash / view keep asking one question.
Check every caller: OCR (`ocr/source.rs`) uses it to choose files to read with `image`, so either
keep a separate `is_decodable_by_image_crate` for OCR, or feed OCR the thumbnail decoder's bitmap
(R6: only if it is free; otherwise keep OCR's scope as is).

## macOS: ImageIO

- `CGImageSourceCreateWithData` on the bytes already read from the one open handle (keep the
  "stat, open once, read from the handle" rule; no path-based API that reopens the file).
- `CGImageSourceCreateThumbnailAtIndex` with `kCGImageSourceCreateThumbnailFromImageAlways`,
  `kCGImageSourceThumbnailMaxPixelSize = 300`, `kCGImageSourceCreateThumbnailWithTransform = true`
  (applies EXIF orientation), `kCGImageSourceShouldCacheImmediately`. Read pixel size from
  `CGImageSourceCopyPropertiesAtIndex` first and refuse > 64 MP like today.
- Bitmap → PNG: draw into an RGBA `CGBitmapContext` and hand the bytes to `image` to encode PNG
  (one encoder for all paths), or `CGImageDestination` PNG; pick the one with less code.
- Crates: `objc2-image-io` / `objc2-core-graphics` (0.3 line, same as the other objc2 crates) or
  the existing `core-graphics` 0.25 + a few `extern "C"` ImageIO declarations — choose the smaller
  dependency change; versions as AGENTS.md (major / minor only).
- Runs on the blocking pool under `DECODE_GATE`, like today.

## SVG: resvg

- `resvg` + `usvg` (latest 0.x minor). Options: `resources_dir = None`, no font database beyond
  what is needed (text in SVGs may render without fonts: acceptable), an `image_href_resolver`
  that refuses every external / data href that is not a small embedded raster (simplest: refuse
  all `href` images), no network (usvg never fetches; confirm).
- Limits: source ≤ 4 MiB for SVG (XML, not pixels), parse with `usvg` limits; target size from the
  SVG's size or viewBox, scaled to fit 300 px; refuse a zero / absurd size.
- Render into a `tiny_skia::Pixmap` (300 px max), encode PNG with the same encoder.
- `cs-security`: SVG is untrusted input from a file the user copied; review parser limits and
  external references; add the crates to the security notes.

## View

- `view.rs` `attach_file_image_preview` (the 130-149 block): drop the `allow_file` branch; every
  image entry goes through the thumbnail path; unsupported → `image_thumbnail_path = None` →
  frontend shows the file icon (existing behaviour for failed thumbnails).
- Check `allow_file` is not needed by anything else for these files (Space preview payload uses
  its own path: confirm in `view.rs` around `image_path`).

## Windows TODO

- `#[cfg(target_os = "windows")]`: heic / heif / avif not supported, comment
  `// TODO(windows): WIC thumbnails for HEIC / AVIF (needs the HEIF / AV1 extensions), see task …`
  — no phase numbers (AGENTS.md). Create the follow-up Trellis task stub so the PC session finds it.

## Trade-offs

- resvg instead of the WebView for SVG: one more dependency, but no original in the WebView and
  no script execution surface; same output on both platforms.
- ImageIO only on macOS now: Windows keeps an icon for HEIC / AVIF until WIC; WebView2 cannot
  draw HEIC anyway, so nothing is lost there; AVIF loses its (original-loading) preview until WIC.

## Rollback

- No data change: revert. Thumbnails already written are swept as orphans by the existing sweeps.
