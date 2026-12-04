//! Plain text → Markdown snippets: fenced code block, inline code span, link.

use super::language::Language;

/// Wraps `text` in a fenced code block. The fence is longer than any backtick run inside, the
/// common indentation is removed (a block copied from the middle of a file starts at column 0)
/// and `language` becomes the info string when known.
pub fn code_block(text: &str, language: Option<Language>) -> String {
    let body = dedent(text.trim_matches(|c| c == '\n' || c == '\r'));
    let fence = "`".repeat((longest_run(&body, '`') + 1).max(3));
    let info = language.map(|language| language.tag).unwrap_or_default();

    format!("{fence}{info}\n{body}\n{fence}")
}

/// Wraps single-line `text` in a code span. The delimiter is longer than any backtick run
/// inside; a span that starts or ends with a backtick gets padding spaces (CommonMark strips
/// one space on each side).
pub fn inline_code(text: &str) -> String {
    let text = text.trim();
    let ticks = "`".repeat(longest_run(text, '`') + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };

    format!("{ticks}{pad}{text}{pad}{ticks}")
}

/// A Markdown link to `url`; without a usable title the URL itself is the text (autolink). A
/// `www.` address without a scheme links to `https://`, or Markdown would read it as a path.
pub fn link(url: &str, title: Option<&str>) -> String {
    let url = url.trim();
    let destination = if url.contains("://") {
        escape_destination(url)
    } else {
        escape_destination(&format!("https://{url}"))
    };
    let title = title
        .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|title| !title.is_empty());

    match title {
        Some(title) => format!("[{}]({destination})", escape_link_text(&title)),
        None => format!("<{destination}>"),
    }
}

/// Whether `text` fits a code span: one non-empty line.
pub fn is_single_line(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && !text.contains('\n') && !text.contains('\r')
}

fn escape_link_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '[' | ']' | '\\' | '*' | '_' | '`' | '<' | '>') {
            out.push('\\');
        }
        out.push(c);
    }

    out
}

/// Percent-encodes the characters that would end or break a link destination.
fn escape_destination(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for c in url.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\\' => out.push_str("%5C"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }

    out
}

fn longest_run(text: &str, target: char) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for c in text.chars() {
        if c == target {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 0;
        }
    }

    longest
}

/// Removes the indentation all non-blank lines share, and trailing spaces on each line.
fn dedent(text: &str) -> String {
    let indent = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);

    text.lines()
        .map(|line| {
            let cut = indent.min(line.len() - line.trim_start_matches([' ', '\t']).len());
            line[cut..].trim_end()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::super::language;
    use super::*;

    #[test]
    fn code_block_uses_language_and_dedents() {
        let text = "    fn a() {\n        1\n    }\n";
        assert_eq!(
            code_block(text, Some(language::RUST)),
            "```rust\nfn a() {\n    1\n}\n```"
        );
    }

    #[test]
    fn code_block_without_language_and_with_inner_fence() {
        let text = "before\n```\ninner\n```";
        assert_eq!(
            code_block(text, None),
            "````\nbefore\n```\ninner\n```\n````"
        );
    }

    #[test]
    fn code_block_keeps_crlf_text_clean() {
        assert_eq!(code_block("a\r\nb\r\n", None), "```\na\nb\n```");
    }

    #[test]
    fn inline_code_handles_backticks() {
        assert_eq!(inline_code("npm i"), "`npm i`");
        assert_eq!(inline_code("a `b` c"), "``a `b` c``");
        assert_eq!(inline_code("`x`"), "`` `x` ``");
    }

    #[test]
    fn single_line_check() {
        assert!(is_single_line("  npm install  "));
        assert!(!is_single_line("a\nb"));
        assert!(!is_single_line("   "));
    }

    #[test]
    fn link_with_title_and_autolink() {
        assert_eq!(
            link("https://example.com/a b", Some("Example [docs]\n page")),
            "[Example \\[docs\\] page](https://example.com/a%20b)"
        );
        assert_eq!(
            link("https://en.wikipedia.org/wiki/Rust_(language)", None),
            "<https://en.wikipedia.org/wiki/Rust_%28language%29>"
        );
        assert_eq!(link("https://x.dev", Some("  ")), "<https://x.dev>");
        assert_eq!(link("www.x.dev", None), "<https://www.x.dev>");
        assert_eq!(
            link("https://x.dev/a\\", Some("X")),
            "[X](https://x.dev/a%5C)"
        );
    }
}
