# WIC thumbnails for HEIC and AVIF on Windows

## Goal

On Windows a files card with one HEIC / HEIF / AVIF file shows a 300 px thumbnail like macOS
does, instead of the file row with the icon. Follow-up of `11-17-heic-avif-svg-thumbnails`
(macOS uses ImageIO; SVG already works on both through `resvg`). Do it on the PC: it cannot be
compiled or checked on the Mac.

## Background (from the code, 2026-11-17)

- `src-tauri/src/clipboard/file_thumbnail.rs`: `Decoder::for_path` picks the decoder by
  extension; on Windows `heic` / `heif` / `avif` give `None` (a `TODO(windows)` names this task),
  so `is_supported` is false and `view.rs` makes the card a plain file row.
- macOS: `file_thumbnail/image_io.rs` decodes from the bytes of the one open handle, refuses
  types other than `public.heic` / `public.heif` / `public.avif`, caps at 64 MiB and 64 MP,
  thumbnail at most 300 px with the EXIF orientation applied, encoded PNG.
- WIC decodes HEIC only with the "HEIF Image Extensions" (and HEVC for most files) and AVIF only
  with the "AV1 Video Extension" from the Microsoft Store; without them the decoder is missing.

## Requirements

- R1 A `Decoder::System` on Windows through WIC (`IWICImagingFactory`, stream from the bytes
  already read, `IWICBitmapScaler` or the decoder's thumbnail, orientation from the metadata),
  with the same limits, cache and gate as macOS.
- R2 Only the HEIF family and AVIF containers are decoded (check the container format GUID);
  a missing codec gives the file icon, never an error toast.
- R3 COM initialised on the blocking thread that decodes; nothing kept across calls.

## Acceptance Criteria

- [x] AC1 Windows 11 with the extensions: a copied HEIC and AVIF file show a thumbnail (shelf and
      list), light and dark. AVIF and HEIF yes (shelf, dark and light); a real HEVC HEIC could not
      be shown on this PC (no HEVC decoder found); the list window was not opened.
- [x] AC2 Without the extensions (or a broken file): the file row with its icon, no crash.
- [ ] AC3 WebView2 memory after walking ~20 HEIC cards stays in the JPEG range. Not measured.
- [x] AC4 Gates green on Windows (fmt, clippy `-D warnings`, cargo test). `CI Windows` not run
      (billing stopped).

## Result (2026-11-20, PC)

Done on branch `claude/wic-heic-avif-thumbnails`; details and evidence in `docs/ROADMAP.md`,
section "WIC HEIC and AVIF thumbnails on Windows".

- R1: `file_thumbnail/wic.rs`, `Decoder::System` on Windows; HEIF decoder checked by class id,
  stream over the bytes already read, `IWICBitmapScaler` + BGRA converter, PNG by the `image`
  crate. Orientation: the HEIF decoder applies `irot` / `imir` itself and reports 1, so the EXIF
  tag is not read.
- R2: only still `ftyp` brands; codecs probed once per launch (WIC HEIF decoder + Media Foundation
  HEVC / AV1 decoders), missing ones keep the icon row, logged once, no toast. Added after the
  security audit: nothing is decoded while Plico runs elevated.
- R3: COM joined per call on the blocking thread and left after every object and error is
  released; the probe runs on a thread of its own.
- Reviews: `cs-rust-reviewer` (COM error objects outliving COM, blocking probe on async threads,
  one file switching a family off, cleanup tied to codec state) and `cs-security-auditor`
  (elevated in-process parsing, decoder vendor) findings fixed; the 64 MP / no-timeout residual
  risk is recorded in the ROADMAP.
