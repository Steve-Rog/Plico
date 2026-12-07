//! The Windows `CF_HTML` header that can end up in front of copied HTML.
//!
//! `CF_HTML` starts with `Version:` / `StartHTML:` / `EndHTML:` / `StartFragment:` /
//! `EndFragment:` lines whose values are byte offsets into the clipboard data. The format allows
//! `StartHTML:-1` / `EndHTML:-1` (no context, only the fragment); clipboard-rs parses the offsets
//! as unsigned numbers, gives up on `-1` and returns the whole data, header included. Stored as
//! is, the header shows up as text, and pasting the item writes it back wrapped in a second
//! header, which the watcher reads as new content: a duplicate item.

use std::borrow::Cow;

/// What clipboard-rs puts around HTML it writes on Windows, unless the HTML already starts with
/// `<html>` / ends with `</html>`; reading the clipboard back returns the wrapped form.
const WRAP_START: &str = "<html>\r\n<body>\r\n<!--StartFragment-->";
const WRAP_END: &str = "<!--EndFragment-->\r\n</body>\r\n</html>";

/// `html` without a leading `CF_HTML` header: the `StartHTML`..`EndHTML` range when both are
/// valid offsets, else everything from the first tag after the header (with `StartHTML:-1` that
/// is the fragment with whatever markup the app put around it). HTML without such a header is
/// returned as is.
pub fn strip_header(html: &str) -> Cow<'_, str> {
    if !html.starts_with("Version:") {
        return Cow::Borrowed(html);
    }

    let mut start_html = None;
    let mut end_html = None;
    let mut header_end = 0;
    for line in html.split_inclusive('\n') {
        let Some((key, value)) = line.trim_end().split_once(':') else {
            break;
        };
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphabetic()) {
            break;
        }

        let value = value.trim().parse::<i64>().ok();
        match key {
            "StartHTML" => start_html = value,
            "EndHTML" => end_html = value,
            _ => {}
        }
        header_end += line.len();
    }

    let context = || {
        let start = usize::try_from(start_html?).ok()?;
        let end = usize::try_from(end_html?).ok()?;
        (header_end <= start && start <= end)
            .then(|| html.get(start..end))
            .flatten()
    };
    if let Some(body) = context() {
        return Cow::Owned(body.to_owned());
    }

    // Windows often ends CF_HTML data with a NUL, which clipboard-rs keeps.
    let rest = html[header_end..].trim_end_matches('\0');
    let body = rest.find('<').map_or(rest, |tag| &rest[tag..]);
    Cow::Owned(body.to_owned())
}

/// The HTML that reading the clipboard returns on Windows after clipboard-rs wrote `html`, when
/// it differs from `html`: the writeback guard must expect that form too.
#[cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "used only on Windows")
)]
pub fn windows_readback(html: &str) -> Option<String> {
    let start = !html.starts_with("<html>");
    let end = !html.ends_with("</html>");
    if !start && !end {
        return None;
    }

    let mut wrapped = String::with_capacity(html.len() + WRAP_START.len() + WRAP_END.len());
    if start {
        wrapped.push_str(WRAP_START);
    }
    wrapped.push_str(html);
    if end {
        wrapped.push_str(WRAP_END);
    }

    Some(wrapped)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds `CF_HTML` data the way Windows apps do, with real byte offsets.
    fn cf_html(body: &str, fragment: &str, no_context: bool) -> String {
        let header_len = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\n\
                          StartFragment:0000000000\r\nEndFragment:0000000000\r\n"
            .len();
        let start_fragment = header_len + body.find(fragment).unwrap();
        let end_fragment = start_fragment + fragment.len();
        let (start_html, end_html) = if no_context {
            ("-000000001".to_owned(), "-000000001".to_owned())
        } else {
            (
                format!("{header_len:010}"),
                format!("{:010}", header_len + body.len()),
            )
        };

        format!(
            "Version:0.9\r\nStartHTML:{start_html}\r\nEndHTML:{end_html}\r\n\
             StartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{body}"
        )
    }

    #[test]
    fn keeps_html_without_a_header() {
        let html = "<p>Version: 2</p>";
        assert!(matches!(strip_header(html), Cow::Borrowed(_)));
        assert_eq!(strip_header(html), html);
    }

    #[test]
    fn no_context_header_keeps_the_markup_after_it() {
        let body = "<html><body><!--StartFragment--><b>è bold</b><!--EndFragment--></body></html>";
        let data = cf_html(body, "<b>è bold</b>", true) + "\0";
        assert_eq!(strip_header(&data), body);
    }

    #[test]
    fn valid_header_keeps_the_whole_context() {
        let body = "<html><body><!--StartFragment--><i>x</i><!--EndFragment--></body></html>";
        let data = cf_html(body, "<i>x</i>", false);
        assert_eq!(strip_header(&data), body);
    }

    #[test]
    fn broken_offsets_fall_back_to_the_first_tag() {
        let data = "Version:1.0\r\nStartHTML:-1\r\nEndHTML:99999\r\nStartFragment:9999\r\n\
                    EndFragment:99999\r\nSourceURL:https://example.com/a\r\n<p>text</p>";
        assert_eq!(strip_header(data), "<p>text</p>");
    }

    #[test]
    fn windows_readback_matches_the_clipboard_rs_wrapping() {
        assert_eq!(windows_readback("<html><p>x</p></html>"), None);
        assert_eq!(
            windows_readback("<b>x</b>").as_deref(),
            Some(
                "<html>\r\n<body>\r\n<!--StartFragment--><b>x</b>\
                 <!--EndFragment-->\r\n</body>\r\n</html>"
            )
        );
        assert_eq!(
            windows_readback("<html><b>x</b>").as_deref(),
            Some("<html><b>x</b><!--EndFragment-->\r\n</body>\r\n</html>")
        );
    }
}
