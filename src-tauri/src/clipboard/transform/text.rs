//! Plain text → plain text for ordinary writing: one line, clean spacing, letter case. Each
//! returns `None` when it would not change the text, so the menu only offers what does something.
//! They are not offered for code, where spacing and case have a meaning (see
//! [`super::options_for`]).

/// Short words that end with a period without ending the sentence. Single letters (`J. Smith`)
/// and dotted ones (`e.g.`) are recognized by shape.
const ABBREVIATIONS: &[&str] = &[
    "approx", "ca", "cfr", "ecc", "es", "etc", "fig", "pag", "vs",
];

/// Invisible characters web pages and documents leave between words. The zero-width joiners stay:
/// emoji and several scripts need them.
const ZERO_WIDTH: &[char] = &['\u{200b}', '\u{feff}'];

/// `text` on one line: every line break, with the spaces and blank lines around it, becomes one
/// space; nothing between Chinese or Japanese characters, which are written without spaces. A
/// soft hyphen at the end of a line goes away with the break.
pub fn single_line(text: &str) -> Option<String> {
    let mut lines = text
        .split(is_line_break)
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let mut out = lines.next()?.to_owned();
    let mut joined = false;
    for line in lines {
        joined = true;
        if out.ends_with('\u{ad}') {
            out.pop();
        } else if !(out.ends_with(is_unspaced) && line.starts_with(is_unspaced)) {
            out.push(' ');
        }
        out.push_str(line);
    }

    joined.then_some(out)
}

/// `text` without surplus spacing: no spaces around a line, runs of spaces inside it become one,
/// at most one blank line in a row and none at the edges. Tabs between words separate the cells
/// of a copied table: they stay, and then so do those at the edges of its lines (empty cells).
/// Line breaks keep their style (`\r\n` or `\n`).
pub fn clean(text: &str) -> Option<String> {
    let line_break = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let unified = text.replace("\r\n", "\n");
    let is_table = unified
        .split(is_line_break)
        .any(|line| line.trim().contains('\t'));
    let mut out = String::with_capacity(text.len());
    let mut blank = false;
    for line in unified.split(is_line_break) {
        let line = line.replace(ZERO_WIDTH, "");
        if line.trim().is_empty() {
            blank = true;
            continue;
        }
        let line = line.trim_matches(|c: char| c.is_whitespace() && !(is_table && c == '\t'));

        if !out.is_empty() {
            out.push_str(line_break);
            if blank {
                out.push_str(line_break);
            }
        }
        blank = false;
        push_single_spaced(&mut out, line);
    }

    changed(text, out)
}

/// `text` in capital letters.
pub fn uppercase(text: &str) -> Option<String> {
    text.chars()
        .any(|c| c.to_uppercase().ne([c]))
        .then(|| text.to_uppercase())
}

/// `text` in small letters.
pub fn lowercase(text: &str) -> Option<String> {
    text.chars()
        .any(|c| c.to_lowercase().ne([c]))
        .then(|| text.to_lowercase())
}

/// `text` with a capital letter at the start of every sentence. The other letters stay as they
/// are (names, acronyms), unless the text has capitals only: then they become small first. A
/// sentence starts at the beginning, after a blank line and after `.`, `!` or `?` followed by a
/// space; a plain line break is not enough, it may be a wrapped line.
pub fn capitalized(text: &str) -> Option<String> {
    let all_capitals =
        !text.chars().any(char::is_lowercase) && text.chars().any(char::is_uppercase);
    let lowered = all_capitals.then(|| text.to_lowercase());
    let source = lowered.as_deref().unwrap_or(text);

    let mut out = String::with_capacity(source.len());
    let mut at_start = true;
    let mut breaks = 0;
    for piece in source.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        if !word.is_empty() {
            at_start |= breaks > 1;
            breaks = 0;
            if at_start {
                push_capitalized(&mut out, word);
            } else {
                out.push_str(word);
            }
            let only_marks = !word.contains(char::is_alphanumeric);
            at_start = ends_sentence(word) || at_start && only_marks;
        }

        let space = &piece[word.len()..];
        if space == "\n" {
            breaks += 1;
        }
        out.push_str(space);
    }

    changed(text, out)
}

/// The line breaks of every platform, with the ones Word and PowerPoint copy (vertical tab) and
/// the Unicode separators.
fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Chinese and Japanese characters and their punctuation. Korean is written with spaces.
fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{3000}'..='\u{30ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ff9f}'
        | '\u{20000}'..='\u{3ffff}')
}

/// Appends `line` with every run of two or more spaces (no-break ones included) as one space.
fn push_single_spaced(out: &mut String, line: &str) {
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let is_space = |c: &char| c.is_whitespace() && *c != '\t';
        if !is_space(&c) || !chars.peek().is_some_and(is_space) {
            out.push(c);
            continue;
        }

        while chars.next_if(is_space).is_some() {}
        out.push(' ');
    }
}

/// Appends `word` with its first letter as a capital, past opening quotes and brackets. A word
/// that starts with a digit, has its own capitals (`iPhone`, but not `l'Italia`) or is an
/// address stays as it is.
fn push_capitalized(out: &mut String, word: &str) {
    let first = word.char_indices().find(|(_, c)| c.is_alphanumeric());
    let is_address = word.contains("://") || word.contains('@') || word.starts_with("www.");
    let has_capitals = |index: usize| {
        word[index..]
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .any(char::is_uppercase)
    };
    let Some((index, letter)) = first.filter(|(index, _)| !is_address && !has_capitals(*index))
    else {
        out.push_str(word);
        return;
    };

    out.push_str(&word[..index]);
    // One letter can become several (`ﬁ` → `FI`): only the first one is the capital.
    let mut capital = letter.to_uppercase();
    out.extend(capital.next());
    out.extend(capital.flat_map(char::to_lowercase));
    out.push_str(&word[index + letter.len_utf8()..]);
}

/// Whether the sentence ends with `word`: `.`, `!` or `?`, closing quotes and brackets aside.
/// Dots of suspension and abbreviations do not end it.
fn ends_sentence(word: &str) -> bool {
    let word = word.trim_end_matches(['"', '\'', '”', '’', '»', ')', ']', '}']);
    if word.ends_with(['!', '?', '؟']) {
        return true;
    }
    let Some(stem) = word.strip_suffix('.').filter(|stem| !stem.ends_with('.')) else {
        return false;
    };

    let stem = stem.trim_start_matches(|c: char| !c.is_alphanumeric());
    let parts: Vec<&str> = stem.split('.').collect();
    let longest_part = if parts.len() == 1 { 1 } else { 2 };
    let is_dotted = parts
        .iter()
        .all(|part| part.chars().count() <= longest_part && part.chars().all(char::is_alphabetic));

    !is_dotted && !ABBREVIATIONS.contains(&stem.to_lowercase().as_str())
}

/// `after`, unless it is empty or differs from `before` only by trailing white space.
fn changed(before: &str, after: String) -> Option<String> {
    (after.trim_end() != before.trim_end() && !after.trim().is_empty()).then_some(after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_lines_with_one_space() {
        assert_eq!(
            single_line("Perché il testo  \r\n copiato\r\n\r\nda un PDF\nva a capo.\n").as_deref(),
            Some("Perché il testo copiato da un PDF va a capo.")
        );
        assert_eq!(single_line("uno\u{b}due").as_deref(), Some("uno due"));
        assert_eq!(
            single_line("привет\nмир 👋🏽\n👩‍💻").as_deref(),
            Some("привет мир 👋🏽 👩‍💻")
        );
        assert_eq!(single_line("안녕\n세계").as_deref(), Some("안녕 세계"));
    }

    #[test]
    fn joins_chinese_lines_and_soft_hyphens_without_a_space() {
        assert_eq!(single_line("你好，\n世界").as_deref(), Some("你好，世界"));
        assert_eq!(single_line("你好\nworld").as_deref(), Some("你好 world"));
        assert_eq!(
            single_line("infor\u{ad}\nmazione").as_deref(),
            Some("informazione")
        );
    }

    #[test]
    fn leaves_text_already_on_one_line() {
        assert_eq!(single_line("one line\n"), None);
        assert_eq!(single_line("two  spaces"), None);
        assert_eq!(single_line(" \n\n "), None);
        assert_eq!(single_line(""), None);
    }

    #[test]
    fn cleans_spaces_and_blank_lines() {
        assert_eq!(
            clean("\n  Ciao   a\u{a0} tutti  \n\n\n\n  è  già\u{200b} tardi 👩‍💻 \n fine\n")
                .as_deref(),
            Some("Ciao a tutti\n\nè già tardi 👩‍💻\nfine")
        );
        assert_eq!(clean("a  b\r\n\r\n\r\nc").as_deref(), Some("a b\r\n\r\nc"));
        assert_eq!(clean("a  b\t\tc").as_deref(), Some("a b\t\tc"));
        assert_eq!(
            clean("a  b\tc\n\td \n e\t").as_deref(),
            Some("a b\tc\n\td\ne\t")
        );
        assert_eq!(clean("\tciao\n\ta tutti").as_deref(), Some("ciao\na tutti"));
    }

    #[test]
    fn leaves_clean_text() {
        assert_eq!(clean("One.\n\nTwo.\n"), None);
        assert_eq!(clean("One.\r\n\r\nTwo.\r\n"), None);
        assert_eq!(clean("10\u{a0}€"), None);
        assert_eq!(clean("  \n \u{200b}\n"), None);
        assert_eq!(clean(""), None);
    }

    #[test]
    fn changes_the_case_of_every_script_that_has_one() {
        assert_eq!(uppercase("perché no? 👍").as_deref(), Some("PERCHÉ NO? 👍"));
        assert_eq!(
            uppercase("привет, straße").as_deref(),
            Some("ПРИВЕТ, STRASSE")
        );
        assert_eq!(lowercase("È VERO").as_deref(), Some("è vero"));
        assert_eq!(lowercase("ΟΔΟΣ").as_deref(), Some("οδο\u{3c2}"));
    }

    #[test]
    fn leaves_text_without_case_to_change() {
        assert_eq!(uppercase("GIÀ 123 1ª"), None);
        assert_eq!(lowercase("già 123"), None);
        for text in ["你好，世界", "مرحبا", "👩‍💻 42", ""] {
            assert_eq!(uppercase(text), None);
            assert_eq!(lowercase(text), None);
            assert_eq!(capitalized(text), None);
        }
    }

    #[test]
    fn capitalizes_every_sentence() {
        assert_eq!(
            capitalized("è tardi. andiamo a Roma? «sì», disse la NASA! (forse no)").as_deref(),
            Some("È tardi. Andiamo a Roma? «Sì», disse la NASA! (Forse no)")
        );
        assert_eq!(
            capitalized("titolo\n\nuna riga\nche continua").as_deref(),
            Some("Titolo\n\nUna riga\nche continua")
        );
        assert_eq!(
            capitalized("titolo\r\n\r\nuna riga\r\nche continua").as_deref(),
            Some("Titolo\r\n\r\nUna riga\r\nche continua")
        );
        assert_eq!(capitalized("👋 ciao").as_deref(), Some("👋 Ciao"));
        assert_eq!(capitalized("l'Italia").as_deref(), Some("L'Italia"));
        assert_eq!(
            capitalized("non lo so. forse").as_deref(),
            Some("Non lo so. Forse")
        );
        assert_eq!(
            capitalized("1. pane\n2. latte").as_deref(),
            Some("1. Pane\n2. Latte")
        );
        assert_eq!(capitalized("ﬁne").as_deref(), Some("Fine"));
        assert_eq!(capitalized("привет").as_deref(), Some("Привет"));
    }

    #[test]
    fn capitalizes_text_in_capitals_only() {
        assert_eq!(
            capitalized("CIAO A TUTTI. COME VA?").as_deref(),
            Some("Ciao a tutti. Come va?")
        );
    }

    #[test]
    fn does_not_take_abbreviations_and_names_for_sentences() {
        for text in [
            "Mele, pere ecc. e altro",
            "Frutta, e.g. mele, p.es. pere",
            "Allora... forse",
            "IPhone e iPad. iPhone",
            "Scrivi. mario@example.com",
            "Vedi. https://example.com",
            "Versione 2.0 beta",
            "3 mele",
        ] {
            assert_eq!(capitalized(text), None, "{text}");
        }
    }
}
