//! JSON → indented or compact JSON. The text is re-spaced token by token, so keys keep their
//! order and numbers / strings stay exactly as written; `serde_json` only checks it is valid.

use serde::de::IgnoredAny;

/// Indentation of the pretty form.
const INDENT: &str = "  ";

/// Largest pretty form: deep nesting multiplies the indentation, so a small source could grow
/// into hundreds of megabytes.
const MAX_PRETTY_BYTES: usize = 16 * 1024 * 1024;

/// Whether `text` is a JSON object or array (a bare number or string is not worth reformatting).
pub fn is_json(text: &str) -> bool {
    let text = text.trim();
    (text.starts_with('{') || text.starts_with('['))
        && serde_json::from_str::<IgnoredAny>(text).is_ok()
}

/// Whether `text` (valid JSON) is on one line, so the pretty form changes it.
pub fn is_one_line(text: &str) -> bool {
    !text.trim().contains('\n')
}

/// `text` (valid JSON) with one value per line, indented by nesting; `None` when that would be
/// larger than [`MAX_PRETTY_BYTES`].
pub fn pretty(text: &str) -> Option<String> {
    reformat(text, true)
}

/// `text` (valid JSON) on one line, without spaces between tokens.
pub fn compact(text: &str) -> String {
    reformat(text, false).unwrap_or_default()
}

fn reformat(text: &str, pretty: bool) -> Option<String> {
    let bytes = text.trim().as_bytes();
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 4);
    let mut depth = 0usize;
    let mut i = 0;

    let newline = |out: &mut Vec<u8>, depth: usize| {
        if pretty {
            out.push(b'\n');
            for _ in 0..depth {
                out.extend_from_slice(INDENT.as_bytes());
            }
        }
    };

    while i < bytes.len() {
        if out.len() > MAX_PRETTY_BYTES {
            return None;
        }

        let byte = bytes[i];
        i += 1;
        match byte {
            b'"' => {
                out.push(byte);
                while i < bytes.len() {
                    let inner = bytes[i];
                    out.push(inner);
                    i += 1;
                    if inner == b'\\' && i < bytes.len() {
                        out.push(bytes[i]);
                        i += 1;
                    } else if inner == b'"' {
                        break;
                    }
                }
            }
            b' ' | b'\t' | b'\n' | b'\r' => {}
            b'{' | b'[' => {
                out.push(byte);
                let close = if byte == b'{' { b'}' } else { b']' };
                let next = bytes[i..]
                    .iter()
                    .position(|b| !b.is_ascii_whitespace())
                    .map(|p| i + p);
                if let Some(next) = next.filter(|&next| bytes[next] == close) {
                    out.push(close);
                    i = next + 1;
                    continue;
                }
                depth += 1;
                newline(&mut out, depth);
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(byte);
            }
            b',' => {
                out.push(byte);
                newline(&mut out, depth);
            }
            b':' => {
                out.push(byte);
                if pretty {
                    out.push(b' ');
                }
            }
            _ => out.push(byte),
        }
    }

    // Only ASCII bytes were added or skipped, and strings were copied whole.
    Some(
        String::from_utf8(out).unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_objects_and_arrays_only() {
        assert!(is_json(r#" {"a": 1} "#));
        assert!(is_json("[1, 2]"));
        assert!(!is_json("42"));
        assert!(!is_json(r#""text""#));
        assert!(!is_json("{a: 1}"));
    }

    #[test]
    fn pretty_keeps_order_and_literals() {
        let text = r#"{"z":1.50,"a":[1,{"k":"x, y: {z}"}],"e":{},"f":[],"s":"q\"\\"}"#;
        assert_eq!(
            pretty(text).unwrap(),
            "{\n  \"z\": 1.50,\n  \"a\": [\n    1,\n    {\n      \"k\": \"x, y: {z}\"\n    }\n  ],\n  \
             \"e\": {},\n  \"f\": [],\n  \"s\": \"q\\\"\\\\\"\n}"
        );
    }

    #[test]
    fn pretty_refuses_a_blown_up_result() {
        let deep = format!("{}{}", "[".repeat(120), "]".repeat(120));
        let text = format!("[{}]", vec![deep; 3_000].join(","));
        assert_eq!(pretty(&text), None);
    }

    #[test]
    fn compact_removes_whitespace_outside_strings() {
        assert_eq!(
            compact("{\n  \"a b\": [ 1, 2 ],\n  \"è\": { }\n}"),
            r#"{"a b":[1,2],"è":{}}"#
        );
    }
}
