//! Code coloring with syntect (Sublime Text grammars, bundled by two-face): one engine for
//! "Paste as colored code" (inline styles, a fixed light look that reads on the white pages of
//! Word, Outlook or Notes) and for the shelf (classes the frontend colors per theme).
//!
//! Tokens are sorted into a few kinds ([`Token`]) by a theme built here whose "colors" are the
//! kind numbers, so syntect's own scope matching (the most specific selector wins) does the
//! sorting, and the real colors live with each output.

use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::OnceLock;

use syntect::easy::HighlightLines;
use syntect::highlighting::{
    Color, ScopeSelectors, StyleModifier, Theme, ThemeItem, ThemeSettings,
};
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

use super::language::{self, Language};

/// Largest text colored: grammars run regular expressions on every line, so a big source would
/// make the paste (or the card) wait.
pub const MAX_HIGHLIGHT_BYTES: usize = 128 * 1024;

/// The kind of a piece of code; the outputs give each kind its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Plain,
    Comment,
    Keyword,
    String,
    Number,
    Function,
    Type,
    Tag,
    Attribute,
    Inserted,
    Deleted,
}

/// Scope selectors of each kind (Sublime scope naming, shared by all grammars).
const KINDS: [(Token, &str); 11] = [
    (
        Token::Plain,
        "keyword.operator, punctuation, variable.parameter, meta.brace",
    ),
    (Token::Comment, "comment, punctuation.definition.comment"),
    (
        Token::Keyword,
        "keyword, storage, variable.language, keyword.operator.word, keyword.operator.logical.python",
    ),
    (Token::String, "string, punctuation.definition.string"),
    (
        Token::Number,
        "constant.numeric, constant.language, constant.character, constant.other, support.constant",
    ),
    (
        Token::Function,
        "entity.name.function, support.function, variable.function, meta.diff.range, \
         meta.diff.range punctuation",
    ),
    (
        Token::Type,
        "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, \
         entity.name.trait, entity.other.inherited-class, support.type, support.class, \
         storage.type.primitive, meta.diff.header, meta.diff.header punctuation",
    ),
    (Token::Tag, "entity.name.tag"),
    (Token::Attribute, "entity.other.attribute-name, support.type.property-name"),
    (Token::Inserted, "markup.inserted, markup.inserted punctuation"),
    (Token::Deleted, "markup.deleted, markup.deleted punctuation"),
];

fn syntaxes() -> &'static SyntaxSet {
    static SET: OnceLock<SyntaxSet> = OnceLock::new();
    SET.get_or_init(two_face::syntax::extra_newlines)
}

fn kinds_theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| Theme {
        settings: ThemeSettings {
            foreground: Some(kind_color(0)),
            ..ThemeSettings::default()
        },
        scopes: KINDS
            .iter()
            .enumerate()
            .filter_map(|(index, (_, selectors))| {
                Some(ThemeItem {
                    scope: ScopeSelectors::from_str(selectors).ok()?,
                    style: StyleModifier {
                        foreground: Some(kind_color(index)),
                        ..StyleModifier::default()
                    },
                })
            })
            .collect(),
        ..Theme::default()
    })
}

fn kind_color(index: usize) -> Color {
    Color {
        r: index as u8,
        g: 0,
        b: 0,
        a: 0xFF,
    }
}

/// The grammar of `language` for `text` (PHP without its `<?php` tag is plain PHP code).
fn syntax_for(language: Language, text: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    if language == language::PHP && !text.contains("<?php") {
        return set.find_syntax_by_name("PHP Source");
    }
    if language == language::DOCKERFILE {
        return set.find_syntax_by_name("Dockerfile");
    }

    let extension = match language.tag {
        "bash" => "sh",
        "csharp" => "cs",
        "javascript" => "js",
        "kotlin" => "kt",
        "powershell" => "ps1",
        "python" => "py",
        "ruby" => "rb",
        "rust" => "rs",
        "typescript" => "ts",
        tag => tag,
    };

    set.find_syntax_by_extension(extension)
        .or_else(|| set.find_syntax_by_token(language.tag))
}

/// Whether `language` can be colored. The pure-Rust regex engine cannot run every grammar:
/// two-face leaves those out (PowerShell).
pub fn supports(language: Language) -> bool {
    syntax_for(language, "").is_some()
}

/// `text` cut into pieces of one kind each, in order; `None` when it is too large, the
/// language has no grammar or a grammar fails.
pub fn tokens(text: &str, language: Language) -> Option<Vec<(Token, &str)>> {
    if text.len() > MAX_HIGHLIGHT_BYTES {
        return None;
    }

    let syntax = syntax_for(language, text)?;
    let mut highlighter = HighlightLines::new(syntax, kinds_theme());
    let mut pieces: Vec<(Token, &str)> = Vec::new();
    let mut start = 0;
    for line in LinesWithEndings::from(text) {
        for (style, piece) in highlighter.highlight_line(line, syntaxes()).ok()? {
            let token = KINDS
                .get(style.foreground.r as usize)
                .map_or(Token::Plain, |(token, _)| *token);
            let end = start + piece.len();
            match pieces.last_mut() {
                Some((last, joined)) if *last == token => {
                    *joined = &text[start - joined.len()..end]
                }
                _ => pieces.push((token, &text[start..end])),
            }
            start = end;
        }
    }

    Some(pieces)
}

/// Colored code for apps that paste HTML: a `<pre>` with inline colors on a light background,
/// in a monospace font.
pub fn to_inline_html(text: &str, language: Language) -> Option<String> {
    let pieces = tokens(text, language)?;
    let mut out = String::with_capacity(text.len() * 3);
    out.push_str(
        "<meta charset=\"utf-8\"><pre style=\"font-family: Menlo, Consolas, 'Courier New', \
         monospace; font-size: 10pt; line-height: 1.4; color: #1f2328; background: #f6f8fa; \
         padding: 8px 12px; white-space: pre;\"><code>",
    );
    for (token, piece) in pieces {
        match light_style(token) {
            Some(style) => {
                let _ = write!(out, "<span style=\"{style}\">");
                escape_into(&mut out, piece);
                out.push_str("</span>");
            }
            None => escape_into(&mut out, piece),
        }
    }
    out.push_str("</code></pre>");

    Some(out)
}

/// The inline style of a kind in the pasted (light) look, after GitHub's light theme.
fn light_style(token: Token) -> Option<&'static str> {
    Some(match token {
        Token::Plain => return None,
        Token::Comment => "color: #6e7781;",
        Token::Keyword => "color: #cf222e;",
        Token::String => "color: #0a3069;",
        Token::Number => "color: #0550ae;",
        Token::Function => "color: #8250df;",
        Token::Type => "color: #953800;",
        Token::Tag => "color: #116329;",
        Token::Attribute => "color: #0550ae;",
        Token::Inserted => "color: #116329; background: #dafbe1;",
        Token::Deleted => "color: #82071e; background: #ffebe9;",
    })
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_grammar() {
        let missing: Vec<&str> = language::ALL
            .into_iter()
            .filter(|language| !supports(*language))
            .map(|language| language.tag)
            .collect();
        assert_eq!(missing, ["powershell"]);
    }

    #[test]
    fn sorts_tokens_by_kind() {
        let text = "// note\nfn main() {\n    let s = \"hi\";\n    let n = 42;\n}\n";
        let pieces = tokens(text, language::RUST).unwrap();
        let kind_of = |needle: &str| {
            pieces
                .iter()
                .find(|(_, piece)| piece.contains(needle))
                .map(|(token, _)| *token)
        };

        assert_eq!(pieces.iter().map(|(_, p)| *p).collect::<String>(), text);
        assert_eq!(kind_of("// note"), Some(Token::Comment));
        assert_eq!(kind_of("fn"), Some(Token::Keyword));
        assert_eq!(kind_of("main"), Some(Token::Function));
        assert_eq!(kind_of("hi"), Some(Token::String));
        assert_eq!(kind_of("42"), Some(Token::Number));
    }

    #[test]
    fn inline_html_escapes_and_colors() {
        let html = to_inline_html("if a < b { return \"<b>\"; }", language::RUST).unwrap();
        assert!(
            html.starts_with("<meta charset=\"utf-8\"><pre style="),
            "{html}"
        );
        assert!(html.contains("&lt; b"), "{html}");
        assert!(html.contains("&quot;&lt;b&gt;&quot;"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
        assert!(html.contains("color: #cf222e;"), "{html}");
    }

    #[test]
    fn colors_a_diff() {
        let pieces = tokens(
            "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n",
            language::DIFF,
        )
        .unwrap();
        assert!(pieces.contains(&(Token::Inserted, "+new\n")), "{pieces:?}");
        assert!(pieces.contains(&(Token::Deleted, "-old\n")), "{pieces:?}");
        assert!(
            pieces.contains(&(Token::Function, "@@ -1 +1 @@\n")),
            "{pieces:?}"
        );
    }

    #[test]
    fn refuses_large_text() {
        let text = "a".repeat(MAX_HIGHLIGHT_BYTES + 1);
        assert_eq!(tokens(&text, language::RUST), None);
    }
}
