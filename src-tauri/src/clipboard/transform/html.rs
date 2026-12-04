//! HTML → GitHub Flavored Markdown with `htmd` (a Rust port of turndown.js).
//!
//! The HTML is copied content, so it is untrusted: it is only parsed (html5ever, no scripting,
//! nothing is fetched or run), scripts / styles / forms are dropped, inline `data:` images become
//! their alt text (a pasted base64 blob would be megabytes of noise), links keep only their text
//! unless they point to the web or an email address, and a document nested deeper than
//! [`MAX_DEPTH`] is refused: html5ever's cost grows with tags × open elements and the Markdown
//! walk recurses (and re-indents quotes and lists) once per level, so a tag scan rejects such
//! input before parsing and the parsed tree is checked again.

use htmd::element_handler::{Element, HandlerResult, Handlers};
use htmd::node::Node;
use htmd::options::{BulletListMarker, CodeBlockStyle, HeadingStyle, LinkStyle, Options};
use htmd::HtmlToMarkdown;

use super::TransformError;

/// Deepest element nesting converted. Real pages and Office HTML stay far below; a deeper tree is
/// hostile or broken input.
pub const MAX_DEPTH: usize = 128;

/// Deepest nesting of quotes and lists: each level re-indents everything inside it, so the work
/// grows with this depth times the text size.
const MAX_BLOCK_DEPTH: usize = 32;

/// Open elements the pre-parse scan accepts: the scan only approximates html5ever's implied end
/// tags, hence the margin over [`MAX_DEPTH`].
const MAX_SCAN_DEPTH: usize = MAX_DEPTH * 2;

/// Start tags the pre-parse scan accepts; with [`MAX_SCAN_DEPTH`] it bounds html5ever's work.
const MAX_TAGS: usize = 200_000;

/// Elements without a closing tag, skipped by the pre-parse depth scan.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
    "wbr",
];

/// Elements a start tag of the same name closes (`<li>a<li>b`), as html5ever does.
const SIBLING_CLOSED_TAGS: &[&str] = &["dd", "dt", "li", "option", "p", "td", "th", "tr"];

/// Elements whose content is raw text: the scan skips to their end tag.
const RAW_TEXT_TAGS: &[&str] = &["script", "style", "textarea", "title", "xmp"];

/// Elements that re-indent their content in Markdown.
const BLOCK_NESTING_TAGS: &[&str] = &["blockquote", "ol", "ul"];

/// Link schemes kept as Markdown links; any other link keeps only its text.
const LINK_SCHEMES: &[&str] = &["http:", "https:", "mailto:"];

/// Tags whose content never belongs in the Markdown.
const SKIPPED_TAGS: &[&str] = &[
    "script", "style", "noscript", "template", "head", "title", "meta", "link", "iframe", "object",
    "embed", "form", "input", "button", "select", "textarea", "svg", "canvas",
];

/// Converts an HTML fragment or document to Markdown.
pub fn to_markdown(html: &str) -> Result<String, TransformError> {
    let converter = HtmlToMarkdown::builder()
        .options(Options {
            heading_style: HeadingStyle::Atx,
            bullet_list_marker: BulletListMarker::Dash,
            code_block_style: CodeBlockStyle::Fenced,
            link_style: LinkStyle::Inlined,
            ul_bullet_spacing: 1,
            ..Default::default()
        })
        .skip_tags(SKIPPED_TAGS.to_vec())
        .add_handler(vec!["img"], image_handler)
        .add_handler(vec!["a"], link_handler)
        .build();

    if !scan_fits(html) {
        log::warn!("HTML too deep or with too many tags before parsing, not converted");
        return Err(TransformError::TooComplex);
    }

    let tree = converter.html_to_tree(html).map_err(|err| {
        log::warn!("parse HTML for Markdown failed: {err}");
        TransformError::Failed
    })?;
    if !tree_fits(&tree.root()) {
        log::warn!("HTML nested too deep, not converted");
        return Err(TransformError::TooComplex);
    }

    let markdown = converter.convert(&tree).map_err(|err| {
        log::warn!("convert HTML to Markdown failed: {err}");
        TransformError::Failed
    })?;

    Ok(tidy(&markdown))
}

/// `data:` images keep only their alt text; other images use htmd's own Markdown image.
fn image_handler(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let inline_data = element
        .node
        .attr("src")
        .is_some_and(|src| src.trim_start().to_ascii_lowercase().starts_with("data:"));
    if !inline_data {
        return handlers.fallback(element);
    }

    let alt = element
        .node
        .attr("alt")
        .map(|alt| alt.trim().to_owned())
        .unwrap_or_default();

    Some(alt.into())
}

/// Links to the web or an email address go through htmd; any other scheme (`javascript:`,
/// `data:`, `file:`…) keeps only the link text. Relative links stay, as htmd writes them.
fn link_handler(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let href = element
        .node
        .attr("href")
        .map(|href| href.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let scheme = href
        .find(':')
        .filter(|&colon| {
            href[..colon]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
        .map(|colon| &href[..=colon]);
    if scheme.is_none_or(|scheme| LINK_SCHEMES.contains(&scheme)) {
        return handlers.fallback(element);
    }

    Some(handlers.walk_children(element.node, element.context))
}

/// Whether the raw tags stay within [`MAX_TAGS`] and [`MAX_SCAN_DEPTH`], without parsing. Tracks
/// open elements by name like a lenient parser: a self-closed non-void tag (`<div/>`) still
/// opens, an end tag closes up to its open element and is ignored when none is open, a start tag
/// of [`SIBLING_CLOSED_TAGS`] closes an open sibling of the same name, comments and raw text are
/// skipped.
fn scan_fits(html: &str) -> bool {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut open: Vec<String> = Vec::new();
    let mut tags = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }

        if lower[i..].starts_with("<!--") {
            i = lower[i + 4..]
                .find("-->")
                .map_or(bytes.len(), |p| i + 4 + p + 3);
            continue;
        }

        let closing = bytes.get(i + 1) == Some(&b'/');
        let start = i + 1 + usize::from(closing);
        let name_len = bytes[start.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count();
        if name_len == 0 {
            i += 1;
            continue;
        }

        let name = &lower[start..start + name_len];
        let end = bytes[start..]
            .iter()
            .position(|&b| b == b'>')
            .map_or(bytes.len(), |p| start + p + 1);

        if closing {
            if let Some(index) = open.iter().rposition(|tag| tag == name) {
                open.truncate(index);
            }
            i = end;
            continue;
        }

        tags += 1;
        if tags > MAX_TAGS {
            return false;
        }
        if VOID_TAGS.contains(&name) {
            i = end;
            continue;
        }
        if RAW_TEXT_TAGS.contains(&name) {
            let close = format!("</{name}");
            i = lower[end.min(bytes.len())..]
                .find(&close)
                .map_or(bytes.len(), |p| end + p);
            continue;
        }

        if SIBLING_CLOSED_TAGS.contains(&name) && open.last().is_some_and(|tag| tag == name) {
            open.pop();
        }
        open.push(name.to_owned());
        if open.len() > MAX_SCAN_DEPTH {
            return false;
        }
        i = end;
    }

    true
}

/// Whether the parsed tree stays within [`MAX_DEPTH`] levels and [`MAX_BLOCK_DEPTH`] nested
/// quotes / lists; walked without recursion.
fn tree_fits(root: &Node<'_>) -> bool {
    let mut stack = vec![(root.clone(), 0usize, 0usize)];
    while let Some((node, level, blocks)) = stack.pop() {
        if level > MAX_DEPTH || blocks > MAX_BLOCK_DEPTH {
            return false;
        }

        let child_blocks = blocks
            + usize::from(
                node.tag_name()
                    .is_some_and(|tag| BLOCK_NESTING_TAGS.contains(&tag)),
            );
        let mut child = node.first_child();
        while let Some(next) = child {
            child = next.next_sibling();
            stack.push((next, level + 1, child_blocks));
        }
    }

    true
}

/// Trims the edges and collapses runs of blank lines (Office HTML is full of empty paragraphs).
fn tidy(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut blank_lines = 0;
    for line in markdown.trim().lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank_lines += 1;
            if blank_lines > 1 {
                continue;
            }
        } else {
            blank_lines = 0;
        }

        out.push_str(line);
        out.push('\n');
    }

    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_common_formatting() {
        let html = r#"<h2>Title</h2><p><b>Bold</b> and <i>italic</i> with a <a href="https://example.com">link</a>.</p><ul><li>one</li><li>two</li></ul>"#;
        assert_eq!(
            to_markdown(html).unwrap(),
            "## Title\n\n**Bold** and *italic* with a [link](https://example.com).\n\n- one\n- two"
        );
    }

    #[test]
    fn converts_tables_to_gfm() {
        let html = "<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>";
        let markdown = to_markdown(html).unwrap();
        assert!(markdown.contains("| A | B |"), "{markdown}");
        assert!(markdown.contains("| 1 | 2 |"), "{markdown}");
    }

    #[test]
    fn drops_scripts_styles_and_inline_images() {
        let html = r#"<style>p{color:red}</style><script>alert(1)</script><p>Text <img src="data:image/png;base64,AAAA" alt="chart"> <img src="https://example.com/a.png" alt="photo"></p>"#;
        assert_eq!(
            to_markdown(html).unwrap(),
            "Text chart ![photo](https://example.com/a.png)"
        );
    }

    #[test]
    fn office_html_collapses_blank_paragraphs() {
        let html = r#"<html><head><meta charset="utf-8"><style>.MsoNormal{}</style></head><body><!--StartFragment--><p class="MsoNormal">One<o:p></o:p></p><p class="MsoNormal"><o:p>&nbsp;</o:p></p><p class="MsoNormal"><o:p>&nbsp;</o:p></p><p class="MsoNormal">Two<o:p></o:p></p><!--EndFragment--></body></html>"#;
        let markdown = to_markdown(html).unwrap();
        assert!(!markdown.contains("\n\n\n"), "{markdown:?}");
        assert!(markdown.starts_with("One"), "{markdown:?}");
        assert!(markdown.ends_with("Two"), "{markdown:?}");
    }

    #[test]
    fn scan_tracks_open_elements_like_a_parser() {
        assert!(scan_fits("<div><p>a<br>b<img src=x/></p></div>"));
        assert!(scan_fits(&"<ul><li>a</li><li>b</li></ul>".repeat(1_000)));
        assert!(scan_fits(&format!("<ul>{}</ul>", "<li>a".repeat(5_000))));
        assert!(scan_fits("a < b and c<d"));
        // Self-closed non-void tags and stray end tags do not close anything in html5ever.
        assert!(!scan_fits(&"<div/>".repeat(MAX_SCAN_DEPTH + 1)));
        assert!(!scan_fits(&"<div></x>".repeat(MAX_SCAN_DEPTH + 1)));
        assert!(!scan_fits(&"<br>".repeat(MAX_TAGS + 1)));
        // Raw text and comments are skipped.
        assert!(scan_fits(&format!(
            "<style>{}</style><!--{}-->",
            "<div>".repeat(MAX_SCAN_DEPTH + 1),
            "<div>".repeat(MAX_SCAN_DEPTH + 1)
        )));
    }

    #[test]
    fn hostile_html_is_refused_quickly() {
        let started = std::time::Instant::now();
        for html in [
            "<div/>".repeat(300_000),
            "<div></x>".repeat(200_000),
            format!("{}x", "<blockquote>".repeat(MAX_BLOCK_DEPTH + 1)),
        ] {
            assert_eq!(to_markdown(&html), Err(TransformError::TooComplex));
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn links_keep_only_web_and_mail_targets() {
        let html = r#"<p><a href="javascript:alert(1)">run</a> <a href="https://a.dev">web</a> <a href="mailto:a@b.c">mail</a> <a href="data:text/html,x">data</a> <a href="/docs">rel</a></p>"#;
        assert_eq!(
            to_markdown(html).unwrap(),
            "run [web](https://a.dev) [mail](mailto:a@b.c) data [rel](/docs)"
        );
    }

    #[test]
    fn refuses_deep_nesting_without_overflowing() {
        let html = format!("{}x{}", "<div>".repeat(100_000), "</div>".repeat(100_000));
        let result = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || to_markdown(&html))
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(result, Err(TransformError::TooComplex));
    }

    #[test]
    fn converts_nesting_up_to_the_limit_on_the_transform_stack() {
        let levels = MAX_DEPTH - 10;
        let html = format!("{}x{}", "<div>".repeat(levels), "</div>".repeat(levels));
        let result = std::thread::Builder::new()
            .stack_size(super::super::TRANSFORM_STACK_BYTES)
            .spawn(move || to_markdown(&html))
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(result.unwrap(), "x");
    }
}
