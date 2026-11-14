//! Image type from the file's first bytes. Sites can send anything with any content type; only
//! formats the WebView shows as plain images are kept (no SVG: it can carry scripts and links).

/// Every extension [`image_extension`] returns; stored preview file names end in one of these.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "gif", "webp", "ico"];

/// File extension for a supported image, or `None`.
pub fn image_extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("jpg");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("ico");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_formats_are_recognised_by_content() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(image_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(image_extension(b"GIF89a...."), Some("gif"));
        assert_eq!(image_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_extension(&[0, 0, 1, 0, 1, 0]), Some("ico"));
    }

    #[test]
    fn svg_html_and_garbage_are_refused() {
        assert_eq!(
            image_extension(b"<svg xmlns=\"http://www.w3.org/2000/svg\">"),
            None
        );
        assert_eq!(image_extension(b"<!doctype html>"), None);
        assert_eq!(image_extension(b""), None);
    }
}
