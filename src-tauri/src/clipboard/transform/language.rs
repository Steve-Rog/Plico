//! Light guess of the programming language of a text: the info string of a Markdown code block,
//! the grammar of colored code and the card's "Code · <language>" label. Only clear signals
//! count: when the text could be prose or several languages, the answer is `None`, which is
//! always correct (no fence language, no colors).
//!
//! An editor that says what it copied wins over the guess: see [`from_editor_mode`].

/// A language the code block can be tagged with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Info string after the opening fence (GitHub / Obsidian / highlight.js name).
    pub tag: &'static str,
    /// Name shown in the menu.
    pub name: &'static str,
}

const fn lang(tag: &'static str, name: &'static str) -> Language {
    Language { tag, name }
}

pub const BASH: Language = lang("bash", "Bash");
pub const C: Language = lang("c", "C");
pub const CPP: Language = lang("cpp", "C++");
pub const CSHARP: Language = lang("csharp", "C#");
pub const CSS: Language = lang("css", "CSS");
pub const DIFF: Language = lang("diff", "Diff");
pub const DOCKERFILE: Language = lang("dockerfile", "Dockerfile");
pub const GO: Language = lang("go", "Go");
pub const HTML: Language = lang("html", "HTML");
pub const JAVA: Language = lang("java", "Java");
pub const JAVASCRIPT: Language = lang("javascript", "JavaScript");
pub const JSON: Language = lang("json", "JSON");
pub const KOTLIN: Language = lang("kotlin", "Kotlin");
pub const PHP: Language = lang("php", "PHP");
pub const POWERSHELL: Language = lang("powershell", "PowerShell");
pub const PYTHON: Language = lang("python", "Python");
pub const RUBY: Language = lang("ruby", "Ruby");
pub const RUST: Language = lang("rust", "Rust");
pub const SQL: Language = lang("sql", "SQL");
pub const SWIFT: Language = lang("swift", "Swift");
pub const TOML: Language = lang("toml", "TOML");
pub const TYPESCRIPT: Language = lang("typescript", "TypeScript");
pub const XML: Language = lang("xml", "XML");
pub const YAML: Language = lang("yaml", "YAML");

/// Every language: its `tag` is what the database stores, so a tag is never renamed.
pub const ALL: [Language; 24] = [
    BASH, C, CPP, CSHARP, CSS, DIFF, DOCKERFILE, GO, HTML, JAVA, JAVASCRIPT, JSON, KOTLIN, PHP,
    POWERSHELL, PYTHON, RUBY, RUST, SQL, SWIFT, TOML, TYPESCRIPT, XML, YAML,
];

/// The language stored under `tag`; `None` for a tag this version does not know (a newer
/// version may store more).
pub fn from_tag(tag: &str) -> Option<Language> {
    ALL.into_iter().find(|language| language.tag == tag)
}

/// What an editor's own language id says (VS Code and its forks put it in `mode` of the
/// `vscode-editor-data` they copy). `Some(None)` for an id that is not code (plain text,
/// Markdown): the guess must not override the editor. `None` for an id we do not know, where the
/// guess still runs.
pub fn from_editor_mode(mode: &str) -> Option<Option<Language>> {
    let language = match mode {
        "plaintext" | "markdown" | "log" => return Some(None),
        "shellscript" | "bash" | "sh" | "zsh" => BASH,
        "c" => C,
        "cpp" | "cuda-cpp" | "objective-cpp" => CPP,
        "csharp" => CSHARP,
        "css" | "scss" | "less" => CSS,
        "diff" | "git-commit" => DIFF,
        "dockerfile" => DOCKERFILE,
        "dockercompose" => YAML,
        "go" => GO,
        "html" | "vue-html" => HTML,
        "java" => JAVA,
        "javascript" | "javascriptreact" => JAVASCRIPT,
        "json" | "jsonc" | "jsonl" => JSON,
        "kotlin" => KOTLIN,
        "php" => PHP,
        "powershell" => POWERSHELL,
        "python" => PYTHON,
        "ruby" => RUBY,
        "rust" => RUST,
        "sql" => SQL,
        "swift" => SWIFT,
        "toml" => TOML,
        "typescript" | "typescriptreact" => TYPESCRIPT,
        "xml" | "xsl" => XML,
        "yaml" => YAML,
        _ => return None,
    };

    Some(Some(language))
}

/// Only the start of a long text is looked at: the guess stays fast on megabytes of text.
const SAMPLE_BYTES: usize = 16 * 1024;

/// Score a language needs before it is named; one weak hint is not enough.
const MIN_SCORE: u32 = 3;

/// Guesses the language of `text`, or `None` when the signals are weak or ambiguous.
pub fn detect(text: &str) -> Option<Language> {
    match guess(text) {
        Guess::Language(language) => Some(language),
        Guess::UnnamedCode | Guess::None => None,
    }
}

/// Whether `text` is code, even when it could be several languages and [`detect`] names none.
pub fn looks_like_code(text: &str) -> bool {
    !matches!(guess(text), Guess::None)
}

/// What [`guess`] makes of a text.
enum Guess {
    Language(Language),
    /// Clearly code, but two or more languages fit it equally well.
    UnnamedCode,
    None,
}

fn guess(text: &str) -> Guess {
    let sample = head(text.trim(), SAMPLE_BYTES);
    if sample.is_empty() {
        return Guess::None;
    }

    if let Some(found) = detect_by_shape(sample) {
        return Guess::Language(found);
    }

    let scores = [
        (C, score_c(sample)),
        (CPP, score_cpp(sample)),
        (SWIFT, score_swift(sample)),
        (KOTLIN, score_kotlin(sample)),
        (PHP, score_php(sample)),
        (RUBY, score_ruby(sample)),
        (TOML, score_toml(sample)),
        (RUST, score_rust(sample)),
        (TYPESCRIPT, score_typescript(sample)),
        (JAVASCRIPT, score_javascript(sample)),
        (PYTHON, score_python(sample)),
        (GO, score_go(sample)),
        (JAVA, score_java(sample)),
        (CSHARP, score_csharp(sample)),
        (SQL, score_sql(sample)),
        (CSS, score_css(sample)),
        (POWERSHELL, score_powershell(sample)),
        (BASH, score_bash(sample)),
        (YAML, score_yaml(sample)),
    ];

    let mut best: Option<(Language, u32)> = None;
    let mut tie = false;
    for (language, score) in scores {
        match best {
            Some((_, top)) if score == top => tie = true,
            Some((_, top)) if score < top => {}
            _ => {
                best = Some((language, score));
                tie = false;
            }
        }
    }

    match best {
        Some((_, score)) if score >= MIN_SCORE && tie => Guess::UnnamedCode,
        Some((language, score)) if score >= MIN_SCORE => Guess::Language(language),
        _ => Guess::None,
    }
}

/// Languages recognized by their first characters: a shebang, a JSON document, markup, PHP, a
/// diff, a Dockerfile.
fn detect_by_shape(sample: &str) -> Option<Language> {
    if let Some(line) = sample.strip_prefix("#!") {
        let first = line.lines().next().unwrap_or_default();
        return [
            ("python", PYTHON),
            ("node", JAVASCRIPT),
            ("ruby", RUBY),
            ("php", PHP),
            ("bash", BASH),
            ("zsh", BASH),
            ("/sh", BASH),
            ("pwsh", POWERSHELL),
        ]
        .into_iter()
        .find(|(needle, _)| first.contains(needle))
        .map(|(_, language)| language);
    }

    if (sample.starts_with('{') || sample.starts_with('['))
        && serde_json::from_str::<serde_json::Value>(sample).is_ok()
        && sample.len() > 2
    {
        return Some(JSON);
    }

    if sample.starts_with("<?php") {
        return Some(PHP);
    }
    if is_diff(sample) {
        return Some(DIFF);
    }
    if is_dockerfile(sample) {
        return Some(DOCKERFILE);
    }

    if sample.starts_with('<') {
        let lower = head(sample, 200).to_ascii_lowercase();
        if lower.starts_with("<?xml") {
            return Some(XML);
        }
        if lower.starts_with("<!doctype html") || lower.starts_with("<html") {
            return Some(HTML);
        }
        if sample.contains("</") && sample.trim_end().ends_with('>') {
            let html_tags = [
                "<div", "<span", "<p>", "<p ", "<a ", "<ul", "<li", "<table", "<body",
            ];
            return if html_tags.iter().any(|tag| lower.contains(tag)) {
                Some(HTML)
            } else {
                Some(XML)
            };
        }
    }

    None
}

fn is_diff(s: &str) -> bool {
    s.starts_with("diff --git ")
        || s.starts_with("Index: ")
        || (s.starts_with("--- ") && s.contains("\n+++ "))
        || (s.starts_with("@@ -") && s.contains(" @@"))
}

/// A `FROM` line first (after comments), then at least one more build instruction.
fn is_dockerfile(s: &str) -> bool {
    const INSTRUCTIONS: [&str; 10] = [
        "RUN ",
        "COPY ",
        "ADD ",
        "WORKDIR ",
        "CMD ",
        "ENTRYPOINT ",
        "EXPOSE ",
        "ENV ",
        "ARG ",
        "USER ",
    ];
    let mut lines = s
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let Some(first) = lines.next() else {
        return false;
    };

    (first.starts_with("FROM ") || first.starts_with("ARG "))
        && lines.any(|line| INSTRUCTIONS.iter().any(|i| line.starts_with(i)))
}

/// C-family hints shared by C and C++.
const C_LIKE: [&str; 9] = [
    "#include ",
    "int main(",
    "void ",
    "NULL",
    "struct ",
    "->",
    "char *",
    "sizeof(",
    "#define ",
];

/// Hints only C++ has (a C file with one of them is C++).
const CPP_ONLY: [&str; 11] = [
    "std::cout",
    "std::vector",
    "std::string",
    "std::endl",
    "cout <<",
    "template <",
    "template<",
    "nullptr",
    "public:",
    "private:",
    "#include <iostream>",
];

fn score_c(s: &str) -> u32 {
    if count(s, &CPP_ONLY) > 0 || !s.contains(';') {
        return 0;
    }

    weight(s, &C_LIKE)
        + 2 * count(
            s,
            &[
                "#include <stdio.h>",
                "#include <stdlib.h>",
                "printf(",
                "malloc(",
            ],
        )
        .min(2)
}

fn score_cpp(s: &str) -> u32 {
    let only = count(s, &CPP_ONLY);
    if only == 0 {
        return 0;
    }

    weight(s, &C_LIKE) + 2 * only.min(3)
}

fn score_swift(s: &str) -> u32 {
    let strong = count(
        s,
        &[
            "import SwiftUI",
            "import UIKit",
            "import Foundation",
            "guard let ",
            "@State ",
            "@Published ",
            "some View",
            "@main",
        ],
    );
    let typed_func = s.lines().map(str::trim_start).any(|line| {
        line.starts_with("func ") && (line.contains(": String") || line.contains(": Int"))
            || line.starts_with("func ") && line.contains(") -> ")
    });
    if strong == 0 && !typed_func {
        return 0;
    }

    3 * strong.min(2)
        + if typed_func { 2 } else { 0 }
        + count(s, &["let ", "var ", "print(", "?? ", "if let "]).min(2)
}

fn score_kotlin(s: &str) -> u32 {
    let funs = s
        .lines()
        .map(str::trim_start)
        .filter(|line| {
            line.starts_with("fun ")
                || [
                    "private fun ",
                    "override fun ",
                    "suspend fun ",
                    "public fun ",
                ]
                .iter()
                .any(|prefix| line.starts_with(prefix))
        })
        .count() as u32;
    let strong = count(
        s,
        &[
            "fun main(",
            "data class ",
            "import kotlin",
            "import android",
            "companion object",
        ],
    );
    if funs == 0 && strong == 0 {
        return 0;
    }

    2 * funs.min(2)
        + 3 * strong.min(2)
        + count(
            s,
            &["val ", "var ", "?.", "!!", "listOf(", "mapOf(", "println("],
        )
        .min(3)
}

fn score_php(s: &str) -> u32 {
    let strong = count(
        s,
        &[
            "<?php",
            "$this->",
            "echo $",
            "public function ",
            "private function ",
            "=> $",
        ],
    );
    if strong == 0 {
        return 0;
    }

    3 * strong.min(2) + count(s, &["function ", "->", "namespace ", "use ", "array("]).min(2)
}

fn score_ruby(s: &str) -> u32 {
    let mut score = 0;
    let mut ends = 0;
    for line in s.lines().map(str::trim) {
        if line.starts_with("def ") && !line.ends_with(':') && !line.contains('{') {
            score += 2;
        }
        if line == "end" {
            ends += 1;
        }
        if line.starts_with("require '")
            || line.starts_with("require \"")
            || line.starts_with("require_relative ")
            || line.starts_with("attr_accessor ")
            || line.starts_with("attr_reader ")
        {
            score += 2;
        }
        if line.starts_with("puts ") || line.contains(" do |") || line.ends_with(" do") {
            score += 1;
        }
    }
    if score == 0 {
        return 0;
    }

    score + ends.min(3)
}

/// TOML (or INI): every line a `[section]`, a `key = value` or a comment, with at least one
/// section, so a few `x = 1` lines of a script are not taken for it.
fn score_toml(s: &str) -> u32 {
    let lines: Vec<&str> = s
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    let is_key = |key: &str| {
        let key = key.trim();
        !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '"'))
    };
    let is_section = |line: &str| {
        let inner = line.trim_start_matches('[').trim_end_matches(']');
        line.starts_with('[') && line.ends_with(']') && is_key(inner)
    };

    let sections = lines.iter().filter(|line| is_section(line)).count();
    let toml_like = lines.iter().all(|line| {
        is_section(line)
            || line
                .split_once(" = ")
                .is_some_and(|(key, value)| is_key(key) && !value.trim().is_empty())
    });
    if lines.len() < 2 || sections == 0 || !toml_like || s.contains(';') {
        return 0;
    }

    lines.len().min(6) as u32
}

fn score_rust(s: &str) -> u32 {
    weight(
        s,
        &[
            "fn ",
            "let mut ",
            "pub fn ",
            "impl ",
            "-> ",
            "::",
            "&self",
            "#[derive",
            "use std::",
        ],
    ) + 2 * count(
        s,
        &[
            "fn main()",
            "println!(",
            "Result<",
            "Option<",
            "pub struct ",
            "match ",
        ],
    )
    .min(2)
}

fn score_typescript(s: &str) -> u32 {
    let js = score_javascript(s);
    let ts = count(
        s,
        &[
            "interface ",
            ": string",
            ": number",
            ": boolean",
            "type ",
            " as const",
            "readonly ",
        ],
    );
    if ts == 0 {
        return 0;
    }

    js + 2 * ts
}

fn score_javascript(s: &str) -> u32 {
    weight(
        s,
        &[
            "const ",
            "let ",
            "=> ",
            "function ",
            "console.log(",
            "import ",
            "export ",
            "===",
            "require(",
        ],
    )
}

fn score_python(s: &str) -> u32 {
    let mut score = 0;
    for line in s.lines().map(str::trim_start) {
        if (line.starts_with("def ") || line.starts_with("class ")) && line.ends_with(':') {
            score += 2;
        }
        if line.starts_with("from ") && line.contains(" import ") {
            score += 2;
        }
        if line.starts_with("import ") && !line.contains(';') && !line.contains('{') {
            score += 1;
        }
        if line.starts_with("elif ") || line.starts_with("print(") || line.contains("self.") {
            score += 1;
        }
    }

    score + count(s, &["__init__", "None", "True", "False"]).min(2)
}

fn score_go(s: &str) -> u32 {
    3 * count(s, &["package main", "func main()"]) + weight(s, &["func ", ":= ", "fmt.", "go "])
}

fn score_java(s: &str) -> u32 {
    3 * count(s, &["public static void main", "System.out.print"])
        + weight(
            s,
            &["public class ", "private ", "import java.", "@Override"],
        )
}

fn score_csharp(s: &str) -> u32 {
    3 * count(s, &["using System", "Console.Write"])
        + weight(s, &["namespace ", "public class ", "{ get; set; }", "var "])
}

fn score_sql(s: &str) -> u32 {
    let upper = s.to_ascii_uppercase();
    let first = upper.split_whitespace().next().unwrap_or_default();
    let starts = [
        "SELECT", "INSERT", "UPDATE", "DELETE", "CREATE", "ALTER", "DROP", "WITH",
    ]
    .contains(&first);
    if !starts {
        return 0;
    }

    2 + count(
        &upper,
        &[
            " FROM ", " WHERE ", " INTO ", " SET ", " TABLE ", " JOIN ", " VALUES",
        ],
    )
}

fn score_css(s: &str) -> u32 {
    let declarations = s
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.ends_with(';')
                && line.contains(": ")
                && !line.contains('(')
                && line.split(':').next().is_some_and(|key| {
                    !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                })
        })
        .count() as u32;
    if declarations == 0 || !s.contains('{') {
        return 0;
    }

    declarations + 1
}

fn score_powershell(s: &str) -> u32 {
    weight(
        s,
        &[
            "Get-",
            "Set-",
            "$env:",
            "Write-Host",
            "-ErrorAction",
            "New-Object",
        ],
    ) + 2 * count(s, &["$PSVersionTable", "Import-Module "])
}

fn score_bash(s: &str) -> u32 {
    let commands = [
        "sudo ", "cd ", "git ", "npm ", "pnpm ", "yarn ", "cargo ", "brew ", "echo ", "export ",
        "curl ", "ls ", "mkdir ", "rm ", "chmod ", "docker ", "apt ", "pip ",
    ];
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let command_lines = lines
        .iter()
        .filter(|line| {
            let line = line.strip_prefix("$ ").unwrap_or(line);
            commands.iter().any(|command| line.starts_with(command))
        })
        .count() as u32;
    if command_lines == 0 {
        return 0;
    }

    // A whole block of commands is a script; one command line among prose is not.
    let all = command_lines as usize == lines.len();
    command_lines + if all { 2 } else { 0 } + count(s, &["fi\n", "done\n", "$("])
}

fn score_yaml(s: &str) -> u32 {
    let lines: Vec<&str> = s
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    if lines.len() < 2 || s.contains('{') || s.contains(';') {
        return 0;
    }

    let yaml_like = lines.iter().all(|line| {
        let line = line.trim_start();
        line.starts_with("- ")
            || line.split_once(':').is_some_and(|(key, rest)| {
                !key.is_empty() && !key.contains(' ') && (rest.is_empty() || rest.starts_with(' '))
            })
    });
    // Flat `Key: value` lines are as likely a mail header or a note: YAML needs some structure.
    let structured = lines.iter().any(|line| {
        line.starts_with([' ', '\t']) || line.starts_with("- ") || line.trim_end().ends_with(':')
    });
    if !yaml_like || !structured {
        return 0;
    }

    lines.len().min(6) as u32
}

/// How many of the `needles` appear at least once, capped so one keyword list cannot win alone.
fn weight(s: &str, needles: &[&str]) -> u32 {
    count(s, needles).min(5)
}

fn count(s: &str, needles: &[&str]) -> u32 {
    needles.iter().filter(|needle| s.contains(*needle)).count() as u32
}

/// The first `max` bytes of `s`, cut on a character boundary.
fn head(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }

    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }

    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_with_wide_characters_does_not_split_them() {
        let text = format!("<p>{}</p>", "è".repeat(200));
        assert_eq!(detect(&text), Some(HTML));
    }

    #[test]
    fn detects_common_languages() {
        let cases = [
            ("fn main() {\n    let mut x = 1;\n    println!(\"{x}\");\n}", RUST),
            ("def add(a, b):\n    return a + b\n\nprint(add(1, 2))", PYTHON),
            ("from os import path\nimport sys\n", PYTHON),
            ("const x = 1;\nconsole.log(x);\nexport function f() {}", JAVASCRIPT),
            ("interface User {\n  name: string;\n}\nconst u: User = { name: \"a\" };", TYPESCRIPT),
            ("package main\n\nfunc main() {\n\tx := 1\n\tfmt.Println(x)\n}", GO),
            ("SELECT id, name FROM users WHERE id = 1;", SQL),
            ("{\"a\": 1, \"b\": [true, null]}", JSON),
            ("<?xml version=\"1.0\"?><note><to>A</to></note>", XML),
            ("<div class=\"x\"><span>hi</span></div>", HTML),
            ("#!/usr/bin/env python3\nprint('hi')", PYTHON),
            ("git status\ngit add .\ngit commit -m \"x\"", BASH),
            (".card {\n  color: red;\n  margin: 0;\n}", CSS),
            ("Get-ChildItem -Path C:\\ -ErrorAction SilentlyContinue | Write-Host", POWERSHELL),
            ("name: plico\nversion: 1.2.4\ndependencies:\n  - htmd", YAML),
            (
                "using System;\nnamespace Demo {\n  class P { static void Main() { Console.WriteLine(1); } }\n}",
                CSHARP,
            ),
        ];

        for (text, expected) in cases {
            assert_eq!(detect(text), Some(expected), "text: {text}");
        }
    }

    #[test]
    fn prose_and_short_text_get_no_language() {
        for text in [
            "Ciao, ci vediamo domani alle 10 in ufficio.",
            "Note: remember to buy milk",
            "hello",
            "",
            "{not json",
            "Let me know if the function works for you.",
        ] {
            assert_eq!(detect(text), None, "text: {text}");
            assert!(!looks_like_code(text), "text: {text}");
        }
    }

    #[test]
    fn code_of_several_possible_languages_is_still_code() {
        let text = "using System;\nSystem.out.print(1);";
        assert_eq!(detect(text), None);
        assert!(looks_like_code(text));
    }

    /// The corpus is invented code shaped like real copies, plus prose that must stay unnamed.
    #[test]
    fn corpus_accuracy() {
        let corpus = include_str!("language_corpus.txt");
        let mut total = 0;
        let mut right = 0;
        let mut wrong = Vec::new();
        for entry in corpus.split("=== ").skip(1) {
            let (tag, text) = entry.split_once('\n').unwrap();
            let tag = tag.trim_end();
            let expected = (tag != "none").then(|| from_tag(tag).unwrap());
            let found = detect(text);
            assert!(
                tag != "none" || !looks_like_code(text),
                "prose as code: {text}"
            );
            total += 1;
            if found == expected {
                right += 1;
            } else if found.is_none() {
                eprintln!("missed {tag}: {}", head(text, 50));
            } else {
                wrong.push(format!("{tag} → {found:?}: {}", head(text, 60)));
            }
        }

        // Saying nothing is always safe; naming the wrong language or naming prose is not.
        assert!(wrong.is_empty(), "wrong guesses: {wrong:#?}");
        assert!(right * 100 / total >= 90, "accuracy {right}/{total}");
        eprintln!("language corpus: {right}/{total} right");
    }

    #[test]
    fn editor_modes_map_to_languages() {
        assert_eq!(from_editor_mode("typescriptreact"), Some(Some(TYPESCRIPT)));
        assert_eq!(from_editor_mode("shellscript"), Some(Some(BASH)));
        assert_eq!(from_editor_mode("plaintext"), Some(None));
        assert_eq!(from_editor_mode("brainfuck"), None);
        for language in ALL {
            assert_eq!(from_tag(language.tag), Some(language));
        }
    }

    #[test]
    fn huge_text_only_samples_the_start() {
        let text = format!(
            "fn main() {{ let mut x = 1; println!(\"x\"); }}\n{}",
            "é".repeat(1 << 20)
        );
        assert_eq!(detect(&text), Some(RUST));
    }
}
