//! Text sub-kind detection and rich text to plain text (pure logic, easy to unit test).
//!
//! Order: `url` > `email` > `color` > `path`.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::db::models::ClipboardSubKind;

/// URL: a single line with a scheme (http/https/ftp/file) or starting with `www.`.
/// Kept strict so that any dotted word is not taken for a link.
static URL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(https?|ftp|file)://[^\s]+$|^www\.[^\s]+\.[^\s]+$")
        .expect("invalid URL regex")
});

/// Email: the local part allows letters, digits, CJK and `.` `+` `_` `-` `%` (common RFC 5321).
static EMAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Za-z0-9._%+\-\u{4e00}-\u{9fa5}]+@[a-zA-Z0-9_-]+(\.[a-zA-Z0-9_-]+)+$")
        .expect("invalid email regex")
});

/// Hex color: #RGB / #RGBA / #RRGGBB / #RRGGBBAA.
static HEX_COLOR_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$")
        .expect("invalid hex color regex")
});

/// Color functions: classic `rgb()/rgba()/hsl()/hsla()` (comma or space syntax)
/// and CSS Color 4/5: `hwb() / lab() / lch() / oklab() / oklch() / color() / color-mix()`.
/// The content inside the parentheses is free (nested functions too); [`is_safe_css_value`]
/// checks safety and balanced parentheses.
static COLOR_FN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(.+\)$")
        .expect("invalid color fn regex")
});

/// CSS gradients: `linear-gradient(...)` / `radial-gradient(...)` / `conic-gradient(...)`
/// and their `repeating-*` forms. Free content inside; [`is_safe_css_value`] checks it.
static GRADIENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(repeating-)?(linear|radial|conic)-gradient\(.+\)$")
        .expect("invalid gradient regex")
});

/// Detects the sub-kind of plain text. Order: url > email > color > path.
/// Returns `None` when nothing matches (ordinary text).
///
/// Note: the `path` branch touches the file system (`exists`) and only accepts **absolute paths**:
/// whether a relative path exists depends on the process cwd (not controlled on the watcher
/// thread), so they are not accepted.
pub fn detect_text_sub_kind(text: &str) -> Option<ClipboardSubKind> {
    let value = text.trim();
    if value.is_empty() {
        return None;
    }

    detect_plain_text_sub_kind(value)
        .or_else(|| is_existing_absolute_path(value).then_some(ClipboardSubKind::Path))
}

/// Classifies normalized plain text without checking whether it names an existing path.
pub(super) fn detect_plain_text_sub_kind(value: &str) -> Option<ClipboardSubKind> {
    if URL_RE.is_match(value) {
        return Some(ClipboardSubKind::Url);
    }
    if EMAIL_RE.is_match(value) {
        return Some(ClipboardSubKind::Email);
    }
    if is_css_color_value(value) {
        return Some(ClipboardSubKind::Color);
    }
    None
}

/// Normalizes any string to a trusted CSS color: after trim it must match the color / gradient
/// rules and pass [`is_safe_css_value`] to return `Some`. Commands use it for the frontend's
/// `colorPreview`, so arbitrary text never reaches a CSS `background` (style injection).
pub fn sanitize_css_color(text: &str) -> Option<String> {
    let value = text.trim();

    if value.is_empty() || !is_css_color_value(value) {
        return None;
    }

    Some(value.to_owned())
}

/// Hex is accepted as soon as it matches (no parentheses, nothing to inject);
/// functions and gradients must also pass [`is_safe_css_value`] (injection, balanced parens).
fn is_css_color_value(value: &str) -> bool {
    if HEX_COLOR_RE.is_match(value) {
        return true;
    }

    if (COLOR_FN_RE.is_match(value) || GRADIENT_RE.is_match(value)) && is_safe_css_value(value) {
        return true;
    }

    false
}

/// Safety check for CSS background values, for syntaxes with free content in parentheses:
/// - refuses `;` / `<` / `>` and other characters that could leave the declaration or open a tag;
/// - refuses known risky tokens such as `url(` / `expression(` / `javascript:` / `@import`;
/// - requires balanced parentheses, so the browser's lenient parser cannot swallow later CSS.
fn is_safe_css_value(value: &str) -> bool {
    if value.contains(';') || value.contains('<') || value.contains('>') {
        return false;
    }

    let lower = value.to_ascii_lowercase();
    if lower.contains("url(")
        || lower.contains("expression(")
        || lower.contains("javascript:")
        || lower.contains("@import")
    {
        return false;
    }

    let mut depth: i32 = 0;
    for ch in value.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }

    depth == 0
}

fn is_existing_absolute_path(value: &str) -> bool {
    let path = Path::new(value);
    path.is_absolute() && path.exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_url() {
        for s in [
            "https://example.com",
            "http://a.b/c?d=1",
            "ftp://host/file",
            "www.example.com",
            "  https://trimmed.com  ",
        ] {
            assert_eq!(
                detect_text_sub_kind(s),
                Some(ClipboardSubKind::Url),
                "should be url: {s:?}"
            );
        }
        // A bare domain or ordinary word without a scheme is not a url.
        assert_eq!(detect_text_sub_kind("example.com"), None);
        assert_eq!(detect_text_sub_kind("hello world"), None);
    }

    #[test]
    fn detects_email() {
        assert_eq!(
            detect_text_sub_kind("user@example.com"),
            Some(ClipboardSubKind::Email)
        );
        assert_eq!(
            detect_text_sub_kind("张三@example.com.cn"),
            Some(ClipboardSubKind::Email)
        );
        // Common local parts EMAIL_RE used to miss: with . + _ - %
        assert_eq!(
            detect_text_sub_kind("first.last@example.com"),
            Some(ClipboardSubKind::Email),
            "dotted local part (first.last@)"
        );
        assert_eq!(
            detect_text_sub_kind("user+tag@gmail.com"),
            Some(ClipboardSubKind::Email),
            "plus-tagged local part (user+tag@)"
        );
        assert_eq!(
            detect_text_sub_kind("name_surname@example.com"),
            Some(ClipboardSubKind::Email),
            "underscore local part (name_surname@)"
        );
        assert_eq!(
            detect_text_sub_kind("user-name@example.com"),
            Some(ClipboardSubKind::Email),
            "hyphen local part (user-name@)"
        );
        assert_eq!(
            detect_text_sub_kind("user%tag@example.com"),
            Some(ClipboardSubKind::Email),
            "percent local part (user%tag@)"
        );
        assert_eq!(detect_text_sub_kind("not@an@email"), None);
    }

    #[test]
    fn detects_color() {
        for s in [
            "#fff",
            "#FFFF",
            "#ffffff",
            "#ffffffff",
            "rgb(1,2,3)",
            "rgba(1,2,3,0.5)",
            "hsl(0, 100%, 50%)",
            "hsla(0,100%,50%,.5)",
        ] {
            assert_eq!(
                detect_text_sub_kind(s),
                Some(ClipboardSubKind::Color),
                "should be color: {s:?}"
            );
        }
        // CSS keywords and values containing url are not colors.
        assert_eq!(detect_text_sub_kind("inherit"), None);
        assert_eq!(detect_text_sub_kind("url(#abc)"), None);
        assert_eq!(detect_text_sub_kind("#xyz"), None);
    }

    #[test]
    fn detects_modern_color_functions() {
        for s in [
            // rgb() / hsl() modern space syntax + slash alpha
            "rgb(255 87 51)",
            "rgb(255 87 51 / 0.5)",
            "hsl(0 100% 50% / 80%)",
            // CSS Color 4 modern color spaces
            "hwb(120 10% 20%)",
            "lab(50% 40 30)",
            "lch(50% 40 30)",
            "oklab(0.7 0.1 0.05)",
            "oklch(0.7 0.15 30)",
            "color(display-p3 1 0 0)",
            "color(rec2020 0.5 0.2 0.8 / 0.6)",
            // CSS Color 5 color-mix (with nested functions)
            "color-mix(in srgb, #fff 50%, #000)",
            "color-mix(in oklch, oklch(0.7 0.15 30), red 20%)",
        ] {
            assert_eq!(
                detect_text_sub_kind(s),
                Some(ClipboardSubKind::Color),
                "should be color (modern fn): {s:?}"
            );
            assert_eq!(sanitize_css_color(s).as_deref(), Some(s));
        }
    }

    #[test]
    fn detects_gradient_as_color() {
        for s in [
            "linear-gradient(to right, #ffdde1, #ee9ca7)",
            "radial-gradient(circle, rgba(0,0,0,0.5) 0%, #fff 100%)",
            "conic-gradient(from 45deg, red, blue)",
            "repeating-linear-gradient(45deg, #000 0 10px, #fff 10px 20px)",
        ] {
            assert_eq!(
                detect_text_sub_kind(s),
                Some(ClipboardSubKind::Color),
                "should be color (gradient): {s:?}"
            );
            assert_eq!(sanitize_css_color(s).as_deref(), Some(s));
        }

        // Gradients with injection risk or unbalanced parentheses: detected, but sanitize refuses.
        for bad in [
            "linear-gradient(to right, url(http://x))",
            "linear-gradient(to right, #fff;color:red)",
            "linear-gradient(to right, #fff",
        ] {
            assert_eq!(sanitize_css_color(bad), None, "should reject: {bad:?}");
        }
    }

    #[test]
    fn detects_existing_absolute_path_only() {
        let dir = std::env::temp_dir();
        let file = dir.join(format!("plico-detect-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&file, b"x").unwrap();

        assert_eq!(
            detect_text_sub_kind(file.to_str().unwrap()),
            Some(ClipboardSubKind::Path)
        );
        // Missing absolute paths and relative paths are not paths.
        assert_eq!(detect_text_sub_kind("/nope/does/not/exist/xyz"), None);
        assert_eq!(detect_text_sub_kind("src"), None);

        std::fs::remove_file(&file).ok();
    }
}
