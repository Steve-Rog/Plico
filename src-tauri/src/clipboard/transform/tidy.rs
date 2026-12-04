//! Code tidying: SQL laid out one clause per line, XML indented, and code copied from a terminal
//! or a listing without its prompts and line numbers. Each returns `None` when it would not
//! change the text, so the menu only offers what does something.

use quick_xml::events::Event;
use quick_xml::{Reader, Writer};
use sqlformat::{FormatOptions, Indent, QueryParams};

/// Largest text tidied: every check runs when the menu opens, so it must stay quick.
pub const MAX_TIDY_BYTES: usize = 64 * 1024;

/// Deepest bracket / element nesting tidied: deeper input is not hand-written code, and both
/// third-party parsers recurse or grow with it.
const MAX_NESTING: usize = 64;
const MAX_XML_DEPTH: usize = 256;

/// `sql` laid out with one clause per line and indented blocks; keywords keep their case.
pub fn sql(sql: &str) -> Option<String> {
    let sql = sql.trim();
    if sql.len() > MAX_TIDY_BYTES || bracket_depth(sql) > MAX_NESTING {
        return None;
    }

    let options = FormatOptions {
        indent: Indent::Spaces(2),
        uppercase: None,
        lines_between_queries: 1,
        ..FormatOptions::default()
    };
    // A third-party parser on copied text: a panic must cost the option, not the menu.
    let formatted =
        std::panic::catch_unwind(|| sqlformat::format(sql, &QueryParams::None, &options)).ok()?;

    changed(sql, formatted)
}

/// The deepest `(` nesting in `text`, counting every bracket (also those in strings: an upper
/// bound is enough).
fn bracket_depth(text: &str) -> usize {
    let mut depth = 0usize;
    let mut deepest = 0;
    for byte in text.bytes() {
        match byte {
            b'(' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }

    deepest
}

/// `xml` indented by two spaces per level. Whitespace-only text between tags is replaced by the
/// indentation, other text is kept. `None` for XML that does not parse, nests deeper than
/// [`MAX_XML_DEPTH`] or would grow past four times [`MAX_TIDY_BYTES`].
pub fn xml(xml: &str) -> Option<String> {
    let xml = xml.trim();
    if xml.len() > MAX_TIDY_BYTES {
        return None;
    }

    let mut reader = Reader::from_str(xml);
    let mut writer = Writer::new_with_indent(Vec::with_capacity(xml.len() * 2), b' ', 2);
    let mut depth = 0usize;
    loop {
        let event = reader.read_event().ok()?;
        match &event {
            Event::Eof => break,
            Event::Text(text) if text.trim().is_empty() => continue,
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.checked_sub(1)?,
            _ => {}
        }
        if depth > MAX_XML_DEPTH {
            return None;
        }
        writer.write_event(event).ok()?;
        if writer.get_ref().len() > 4 * MAX_TIDY_BYTES {
            return None;
        }
    }
    if depth != 0 {
        return None;
    }

    changed(xml, String::from_utf8(writer.into_inner()).ok()?)
}

/// `text` without shell / REPL prompts (`$ `, `>>> `, `... `, `PS C:\>`, `C:\>`) at the start
/// of its lines, and without line numbers when every line has one, counting up (`12 |`, `12:`,
/// `12<tab>`). Prompts are only removed when the first non-empty line has one, so a `$ ` inside
/// ordinary text stays. A bare `> ` is left alone: it is just as likely a Markdown quote. Line
/// breaks keep their style (`\r\n` or `\n`).
pub fn without_prompts(text: &str) -> Option<String> {
    if text.len() > MAX_TIDY_BYTES {
        return None;
    }

    let lines: Vec<&str> = text.lines().collect();
    let numbered = strip_line_numbers(&lines);
    let lines: Vec<&str> = numbered.clone().unwrap_or(lines);
    let prompted = lines
        .iter()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|first| has_prompt(first));
    if numbered.is_none() && !prompted {
        return None;
    }

    let stripped = if prompted {
        strip_prompts(&lines)
    } else {
        lines
    };
    let line_break = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut result = stripped.join(line_break);
    if text.ends_with('\n') {
        result.push_str(line_break);
    }

    changed(text, result)
}

fn has_prompt(line: &str) -> bool {
    line.starts_with(">>> ") || strip_shell_prompt(line).len() != line.len()
}

/// The lines without their prompts; `... ` only counts as one right after a `>>> ` line.
fn strip_prompts<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut in_python = false;
    lines
        .iter()
        .map(|line| {
            if let Some(rest) = line.strip_prefix(">>> ") {
                in_python = true;
                return rest;
            }
            if in_python {
                if let Some(rest) = line.strip_prefix("... ") {
                    return rest;
                }
            }
            in_python = false;
            strip_shell_prompt(line)
        })
        .collect()
}

fn strip_shell_prompt(line: &str) -> &str {
    if let Some(rest) = line.strip_prefix("$ ") {
        return rest;
    }
    if let Some(rest) = line.strip_prefix("PS>") {
        return rest.strip_prefix(' ').unwrap_or(rest);
    }

    // `PS C:\path> cmd` and `C:\path>cmd`.
    let windows = line.strip_prefix("PS ").unwrap_or(line);
    let bytes = windows.as_bytes();
    let is_path =
        bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if is_path {
        if let Some(end) = windows.find('>') {
            let rest = &windows[end + 1..];
            return rest.strip_prefix(' ').unwrap_or(rest);
        }
    }

    line
}

/// The lines without their numbers, when every line (two or more) starts with a number, the
/// numbers count up by one and all use the same separator: `|` or `:` (spaces allowed before
/// it), or a tab. A bare space is no separator: `3 apples` is ordinary text.
fn strip_line_numbers<'a>(lines: &[&'a str]) -> Option<Vec<&'a str>> {
    if lines.len() < 2 {
        return None;
    }

    let mut previous: Option<u64> = None;
    let mut separator: Option<char> = None;
    let mut stripped = Vec::with_capacity(lines.len());
    for line in lines {
        let digits_start = line.len() - line.trim_start_matches(' ').len();
        let digits = line[digits_start..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        if digits == 0 || digits > 6 {
            return None;
        }

        let number: u64 = line[digits_start..digits_start + digits].parse().ok()?;
        if previous.is_some_and(|p| number != p + 1) {
            return None;
        }
        previous = Some(number);

        let rest = &line[digits_start + digits..];
        if rest.is_empty() {
            stripped.push(rest);
            continue;
        }

        let after_spaces = rest.trim_start_matches(' ');
        let (this, code) = match after_spaces.chars().next() {
            Some(bar @ ('|' | ':')) => {
                let code = &after_spaces[1..];
                (bar, code.strip_prefix(' ').unwrap_or(code))
            }
            _ if rest.starts_with('\t') => ('\t', &rest[1..]),
            _ => return None,
        };
        if *separator.get_or_insert(this) != this {
            return None;
        }
        stripped.push(code);
    }

    Some(stripped)
}

fn changed(before: &str, after: String) -> Option<String> {
    (after.trim_end() != before.trim_end() && !after.trim().is_empty()).then_some(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_sql() {
        assert_eq!(
            sql("select id, name from users where id = 1 order by name").as_deref(),
            Some("select\n  id,\n  name\nfrom\n  users\nwhere\n  id = 1\norder by\n  name")
        );
        let tidy = sql("select id, name from users").unwrap();
        assert_eq!(sql(&tidy), None);
    }

    #[test]
    fn indents_xml() {
        assert_eq!(
            xml("<a><b x=\"1\">text &amp; more</b><c/></a>").as_deref(),
            Some("<a>\n  <b x=\"1\">text &amp; more</b>\n  <c/>\n</a>")
        );
        assert_eq!(xml("<a>\n  <b/>\n</a>"), None);
        assert_eq!(xml("<a><b></a>"), None);
        assert_eq!(xml("<a>"), None);
    }

    #[test]
    fn removes_prompts() {
        assert_eq!(
            without_prompts("$ npm install\n$ npm run dev\n").as_deref(),
            Some("npm install\nnpm run dev\n")
        );
        assert_eq!(
            without_prompts(">>> for x in xs:\n...     print(x)\n1").as_deref(),
            Some("for x in xs:\n    print(x)\n1")
        );
        assert_eq!(
            without_prompts("PS C:\\Users\\dev> Get-Process\nC:\\>dir").as_deref(),
            Some("Get-Process\ndir")
        );
        assert_eq!(without_prompts("> a quote\n> in Markdown"), None);
        assert_eq!(without_prompts("costs $5 now"), None);
        assert_eq!(without_prompts("% of users\n% of admins"), None);
        assert_eq!(without_prompts("Run this:\n$ make"), None);
    }

    #[test]
    fn keeps_crlf_line_breaks() {
        assert_eq!(
            without_prompts("$ cd app\r\n$ make\r\n").as_deref(),
            Some("cd app\r\nmake\r\n")
        );
        assert_eq!(without_prompts("fn main() {\r\n}\r\n"), None);
    }

    #[test]
    fn refuses_deep_nesting() {
        let deep_sql = format!("select {}1{}", "(".repeat(65), ")".repeat(65));
        assert_eq!(sql(&deep_sql), None);
        let deep_xml = format!("{}{}", "<a>".repeat(257), "</a>".repeat(257));
        assert_eq!(xml(&deep_xml), None);
        let fine_xml = format!("{}{}", "<a>".repeat(3), "</a>".repeat(3));
        assert!(xml(&fine_xml).is_some());
    }

    #[test]
    fn removes_line_numbers_only_when_every_line_counts_up() {
        assert_eq!(
            without_prompts(" 9 | fn main() {\n10 |     run();\n11 | }").as_deref(),
            Some("fn main() {\n    run();\n}")
        );
        assert_eq!(
            without_prompts("1\tlet a = 1;\n2\tlet b = 2;").as_deref(),
            Some("let a = 1;\nlet b = 2;")
        );
        assert_eq!(without_prompts("1. buy milk\n2. call Anna"), None);
        assert_eq!(without_prompts("3 apples\n5 pears"), None);
        assert_eq!(without_prompts("3 apples\n4 pears"), None);
    }
}
