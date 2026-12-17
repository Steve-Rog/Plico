//! Extracts the icon of any file path as PNG bytes, on both platforms.
//! macOS uses NSWorkspace.iconForFile, Windows SHGetFileInfo, wrapped by `file_icon_provider`.

use std::path::Path;

use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder, RgbaImage};

/// Default pixel size for app icons and file-type icons.
/// 256 covers ~96–128 pt on Retina (list cards and drag previews use the same file);
/// one PNG is ~20–60 KB and they are cached per file type (usually a few dozen in total).
pub(super) const DEFAULT_ICON_PIXEL_SIZE: u32 = 256;

/// Icon cache key for folders. `<>` cannot appear in macOS/Windows file names, so no clash.
pub const DIR_CACHE_KEY: &str = "<dir>";

/// Builds the cache key of a file icon, used to query `file_type_icons`.
///
/// Rules:
/// - folder: [`DIR_CACHE_KEY`]
/// - `.app` / `.exe`: the full path (each bundle cached on its own)
/// - with an extension: `.pdf`, `.txt` (lowercase, with the dot)
/// - without an extension: the file name (`Makefile`, `README`: the OS decides on its own icon)
pub fn get_icon_cache_key(path: &Path) -> String {
    if path.is_dir() {
        return DIR_CACHE_KEY.to_string();
    }

    let extname = path.extension().and_then(|s| s.to_str()).unwrap_or("");

    // .app / .exe: full path
    if (cfg!(target_os = "macos") && extname == "app")
        || (cfg!(target_os = "windows") && extname == "exe")
    {
        return path.to_string_lossy().to_string();
    }

    // No extension: the file name (the OS may have a specific icon, e.g. Makefile, else a generic one)
    if extname.is_empty() {
        return path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
    }

    // Ordinary extension: lowercase, with the dot
    format!(".{}", extname.to_lowercase())
}

/// Extracts the icon of a path as PNG bytes. `size` `None` uses the built-in default.
/// Any failure returns `None`; the caller decides the fallback.
pub fn icon_png(path: &Path, size: Option<u32>) -> Option<Vec<u8>> {
    let icon = read_icon(path, size.unwrap_or(DEFAULT_ICON_PIXEL_SIZE))?;

    encode_png(&icon)
}

/// Reads the icon of a path as RGBA pixels; `None` (logged) when the system has none.
pub(super) fn read_icon(path: &Path, size: u32) -> Option<RgbaImage> {
    let icon = match file_icon_provider::get_file_icon(path, size as u16) {
        Ok(icon) => icon,
        Err(err) => {
            log::warn!("icon: get_file_icon failed for {}: {err:?}", path.display());
            return None;
        }
    };

    RgbaImage::from_raw(icon.width, icon.height, icon.pixels)
}

/// Encodes icon pixels as PNG bytes; `None` (logged) on failure.
pub(super) fn encode_png(icon: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(icon.as_raw().len() / 2);
    let encoder = PngEncoder::new(&mut out);
    if let Err(err) = encoder.write_image(
        icon.as_raw(),
        icon.width(),
        icon.height(),
        ExtendedColorType::Rgba8,
    ) {
        log::warn!("icon: encode PNG failed: {err}");
        return None;
    }

    Some(out)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn icon_png_for_finder_returns_bytes() {
        let path = PathBuf::from("/System/Library/CoreServices/Finder.app");
        let png = icon_png(&path, None).expect("expected PNG bytes");
        assert!(png.len() > 100, "PNG too small: {}", png.len());
        // PNG signature
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        println!("Finder.app icon PNG size: {} bytes", png.len());
    }
}
