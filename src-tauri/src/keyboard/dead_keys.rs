//! Dead-key composition for type-to-search on Windows.
//!
//! The keyboard hook translates keys with `ToUnicodeEx` and the "do not change keyboard state"
//! flag, so Windows never composes "´ then e" for us: a dead key only returns its spacing accent.
//! The hook keeps that accent and composes it with the next typed text here, the way Windows
//! itself would: a matching letter gets the accent ("é"), Space gives the accent alone, anything
//! else gives the accent followed by the text.

use unicode_normalization::UnicodeNormalization;

/// Composes a pending dead key (its spacing accent, as `ToUnicodeEx` returns it) with the text
/// typed next.
pub fn compose(dead: char, next: &str) -> String {
    if next == " " {
        return dead.to_string();
    }

    let mut chars = next.chars();
    let (Some(base), None) = (chars.next(), chars.next()) else {
        return format!("{dead}{next}");
    };
    // US-International uses its own table here, not Unicode: ' then c types ç, not ć.
    if dead == '\'' && matches!(base, 'c' | 'C') {
        return if base == 'c' { "ç" } else { "Ç" }.to_string();
    }
    let Some(marks) = combining_marks(dead) else {
        return format!("{dead}{next}");
    };

    let composed: String = std::iter::once(base)
        .chain(marks.iter().copied())
        .nfc()
        .collect();
    if composed.chars().count() == 1 {
        return composed;
    }

    format!("{dead}{next}")
}

/// The combining marks for a dead key's spacing accent. The US-International layout returns the
/// ASCII apostrophe and double quote for its acute and diaeresis dead keys; the Greek layout has
/// tonos and dialytika-tonos.
fn combining_marks(dead: char) -> Option<&'static [char]> {
    let marks: &[char] = match dead {
        '\u{00B4}' | '\'' | '\u{0384}' => &['\u{0301}'],
        '`' => &['\u{0300}'],
        '^' | '\u{02C6}' => &['\u{0302}'],
        '~' | '\u{02DC}' => &['\u{0303}'],
        '\u{00AF}' => &['\u{0304}'],
        '\u{02D8}' => &['\u{0306}'],
        '\u{02D9}' => &['\u{0307}'],
        '\u{00A8}' | '"' => &['\u{0308}'],
        '\u{0385}' => &['\u{0308}', '\u{0301}'],
        '\u{02DA}' | '\u{00B0}' => &['\u{030A}'],
        '\u{02DD}' => &['\u{030B}'],
        '\u{02C7}' => &['\u{030C}'],
        '\u{00B8}' => &['\u{0327}'],
        '\u{02DB}' => &['\u{0328}'],
        _ => return None,
    };

    Some(marks)
}

#[cfg(test)]
mod tests {
    use super::compose;

    #[test]
    fn accent_and_matching_letter_compose() {
        assert_eq!(compose('\u{00B4}', "e"), "é");
        assert_eq!(compose('`', "a"), "à");
        assert_eq!(compose('^', "o"), "ô");
        assert_eq!(compose('\u{00A8}', "u"), "ü");
        assert_eq!(compose('~', "n"), "ñ");
        assert_eq!(compose('\u{00B8}', "c"), "ç");
        assert_eq!(compose('\u{02C7}', "s"), "š");
        assert_eq!(compose('\u{02DA}', "a"), "å");
    }

    #[test]
    fn capitals_compose_too() {
        assert_eq!(compose('\u{00B4}', "E"), "É");
        assert_eq!(compose('^', "A"), "Â");
    }

    #[test]
    fn us_international_quote_dead_keys_compose() {
        assert_eq!(compose('\'', "e"), "é");
        assert_eq!(compose('"', "o"), "ö");
    }

    #[test]
    fn us_international_quote_then_c_types_cedilla() {
        assert_eq!(compose('\'', "c"), "ç");
        assert_eq!(compose('\'', "C"), "Ç");
        assert_eq!(compose('\u{00B4}', "c"), "ć");
    }

    #[test]
    fn greek_tonos_and_dialytika_tonos_compose() {
        assert_eq!(compose('\u{0384}', "α"), "ά");
        assert_eq!(compose('\u{0385}', "ι"), "ΐ");
    }

    #[test]
    fn space_gives_the_accent_alone() {
        assert_eq!(compose('\u{00B4}', " "), "\u{00B4}");
        assert_eq!(compose('\'', " "), "'");
    }

    #[test]
    fn letter_without_a_composed_form_keeps_both() {
        assert_eq!(compose('\u{00B4}', "x"), "\u{00B4}x");
        assert_eq!(compose('^', "1"), "^1");
        assert_eq!(compose('\'', "t"), "'t");
    }

    #[test]
    fn unknown_dead_key_or_longer_text_keeps_both() {
        assert_eq!(compose('*', "e"), "*e");
        assert_eq!(compose('\u{00B4}', "ab"), "\u{00B4}ab");
    }
}
