//! Markdown → rich text: the Markdown source rendered to HTML with `pulldown-cmark` (GFM tables,
//! strikethrough, task lists), so apps like Notes, Word or Outlook paste it formatted.
//!
//! The source is copied text, so it is untrusted: raw HTML in it is written as text (never as
//! markup), links keep their target only for the web and email (a pasted fragment has no base
//! for a relative one, and `//host` would become a network share in Office on Windows), and
//! images become links, so the app pasted into never loads anything by itself.

use pulldown_cmark::{html, CowStr, Event, Options, Parser, Tag, TagEnd};

/// Link schemes kept as links; any other link keeps only its text.
const LINK_SCHEMES: &[&str] = &["http", "https", "mailto"];

/// Bytes read by [`looks_like_markdown`]; the start of a long text tells enough.
const SNIFF_BYTES: usize = 64 * 1024;

/// Whether `text` reads as Markdown and not as plain prose: a heading, a code fence or a table
/// is enough; otherwise lists, quotes, links, bold and code spans add up. In text recognized as
/// `code`, a `#` line is a comment, not a heading.
pub fn looks_like_markdown(text: &str, code: bool) -> bool {
    let text = head(text, SNIFF_BYTES);
    let mut score = 0;
    let mut list_lines = 0;
    let mut link = false;
    for line in text.lines() {
        let line = line.trim_start();
        if (!code && is_heading(line)) || line.starts_with("```") || line.starts_with("~~~") {
            return true;
        }
        if is_table_rule(line) {
            return true;
        }
        if is_list_item(line) {
            list_lines += 1;
        }
        if line.starts_with("> ") {
            score += 1;
        }
        link = link || has_link(line);
    }

    score += list_lines.min(2);
    if link {
        score += 2;
    }
    if text.contains("**") {
        score += 1;
    }
    if text.matches('`').count() >= 2 {
        score += 1;
    }

    score >= 3
}

/// Renders Markdown to an HTML fragment.
pub fn to_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    // One entry per open link / image: whether its start was dropped, so is its end.
    let mut dropped = Vec::new();
    let events = Parser::new_ext(markdown, options).filter_map(|event| match event {
        Event::Html(raw) | Event::InlineHtml(raw) => Some(Event::Text(raw)),
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        })
        | Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let safe = is_safe_target(&dest_url);
            dropped.push(!safe);
            safe.then_some(Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }))
        }
        Event::End(TagEnd::Link | TagEnd::Image) => {
            if dropped.pop().unwrap_or(true) {
                return None;
            }
            Some(Event::End(TagEnd::Link))
        }
        event => Some(event),
    });

    let mut out = String::with_capacity(markdown.len() * 3 / 2);
    out.push_str("<meta charset=\"utf-8\">");
    html::push_html(&mut out, events);

    out
}

fn is_heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with(' ')
}

fn is_table_rule(line: &str) -> bool {
    line.contains('|')
        && line.contains("---")
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn is_list_item(line: &str) -> bool {
    if line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ") {
        return true;
    }

    let digits = line.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && digits < 10 && line[digits..].starts_with(". ")
}

/// A `[text](target)` link on one line, found in a single pass: the first `[`, then `](`, then a
/// target without spaces up to `)`.
fn has_link(line: &str) -> bool {
    let Some(open) = line.find('[') else {
        return false;
    };
    let Some(middle) = line[open..].find("](").map(|p| open + p + 2) else {
        return false;
    };
    let target = line[middle..]
        .split(|c: char| c == ')' || c.is_whitespace())
        .next()
        .unwrap_or_default();

    !target.is_empty() && line[middle + target.len()..].starts_with(')')
}

/// Whether a link target is kept: the web or email only.
fn is_safe_target(target: &CowStr<'_>) -> bool {
    let Some((scheme, _)) = target.trim().split_once(':') else {
        return false;
    };

    LINK_SCHEMES
        .iter()
        .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
}

/// The first `max` bytes of `text`, cut at a character boundary.
fn head(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }

    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }

    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_markdown_but_not_prose() {
        assert!(looks_like_markdown("# Notes\n\nSome text", false));
        assert!(looks_like_markdown("Run:\n\n```\nnpm i\n```", false));
        assert!(looks_like_markdown(
            "| a | b |\n|---|---|\n| 1 | 2 |",
            false
        ));
        assert!(looks_like_markdown("- one\n- two\n\nSee **this**", false));
        assert!(looks_like_markdown(
            "Read [the docs](https://a.dev) and **this**",
            false
        ));
        assert!(!looks_like_markdown(
            "Just a sentence, nothing else.",
            false
        ));
        assert!(!looks_like_markdown("- one\n- two", false));
        assert!(!looks_like_markdown("#hashtag and C# code", false));
        assert!(!looks_like_markdown("a = [1](2 3) but no", false));
        assert!(!looks_like_markdown("# install deps\npip install x", true));
        assert!(looks_like_markdown("```sh\nls\n```", true));
    }

    #[test]
    fn link_sniffing_stays_linear() {
        let hostile = format!("[{}", "](".repeat(500_000));
        let started = std::time::Instant::now();
        assert!(!looks_like_markdown(&hostile, false));
        assert!(started.elapsed() < std::time::Duration::from_secs(1));
    }

    #[test]
    fn renders_gfm() {
        let html = to_html(
            "# Title\n\n**Bold** ~~gone~~ --force \"q\"\n\n| a | b |\n|---|---|\n| 1 | 2 |",
        );
        assert!(html.starts_with("<meta charset=\"utf-8\">"), "{html}");
        assert!(html.contains("<h1>Title</h1>"), "{html}");
        assert!(html.contains("<strong>Bold</strong>"), "{html}");
        assert!(html.contains("<del>gone</del>"), "{html}");
        assert!(html.contains("--force \"q\""), "{html}");
        assert!(html.contains("<table>"), "{html}");
    }

    #[test]
    fn raw_html_and_unsafe_links_stay_text() {
        let html = to_html(
            "<script>alert(1)</script>\n\nA <b>tag</b>, [run](javascript:alert(1)), \
             [web](https://a.dev), ![pic](https://a.dev/p.png), [rel](/docs), \
             [share](//host/share)",
        );
        assert!(!html.contains("<script"), "{html}");
        assert!(html.contains("&lt;script&gt;"), "{html}");
        assert!(html.contains("&lt;b&gt;tag&lt;/b&gt;"), "{html}");
        assert!(!html.contains("javascript:"), "{html}");
        assert!(html.contains("run"), "{html}");
        assert!(
            html.contains(r#"<a href="https://a.dev">web</a>"#),
            "{html}"
        );
        assert!(!html.contains("<img"), "{html}");
        assert!(
            html.contains(r#"<a href="https://a.dev/p.png">pic</a>"#),
            "{html}"
        );
        assert!(!html.contains("/docs"), "{html}");
        assert!(!html.contains("//host"), "{html}");
    }

    #[test]
    fn nested_unsafe_link_and_image_close_cleanly() {
        let html = to_html(
            "[![x](javascript:a)](javascript:b) and [![y](https://a.dev/y.png)](javascript:c)",
        );
        assert_eq!(
            html.matches("<a ").count(),
            html.matches("</a>").count(),
            "{html}"
        );
        assert!(
            html.contains(r#"<a href="https://a.dev/y.png">y</a>"#),
            "{html}"
        );
    }
}
