//! Light guess of the programming language of a text, for the info string of a Markdown code
//! block. Only clear signals count: when the text could be prose or several languages, the
//! answer is `None` and the fence gets no language, which is always correct Markdown.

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
pub const CSHARP: Language = lang("csharp", "C#");
pub const CSS: Language = lang("css", "CSS");
pub const GO: Language = lang("go", "Go");
pub const HTML: Language = lang("html", "HTML");
pub const JAVA: Language = lang("java", "Java");
pub const JAVASCRIPT: Language = lang("javascript", "JavaScript");
pub const JSON: Language = lang("json", "JSON");
pub const POWERSHELL: Language = lang("powershell", "PowerShell");
pub const PYTHON: Language = lang("python", "Python");
pub const RUST: Language = lang("rust", "Rust");
pub const SQL: Language = lang("sql", "SQL");
pub const TYPESCRIPT: Language = lang("typescript", "TypeScript");
pub const XML: Language = lang("xml", "XML");
pub const YAML: Language = lang("yaml", "YAML");

/// Only the start of a long text is looked at: the guess stays fast on megabytes of text.
const SAMPLE_BYTES: usize = 16 * 1024;

/// Score a language needs before it is named; one weak hint is not enough.
const MIN_SCORE: u32 = 3;

/// Guesses the language of `text`, or `None` when the signals are weak or ambiguous.
pub fn detect(text: &str) -> Option<Language> {
    let sample = head(text.trim(), SAMPLE_BYTES);
    if sample.is_empty() {
        return None;
    }

    if let Some(found) = detect_by_shape(sample) {
        return Some(found);
    }

    let scores = [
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
        Some((language, score)) if score >= MIN_SCORE && !tie => Some(language),
        _ => None,
    }
}

/// Languages recognized by their first characters: a shebang, a JSON document, markup.
fn detect_by_shape(sample: &str) -> Option<Language> {
    if let Some(line) = sample.strip_prefix("#!") {
        let first = line.lines().next().unwrap_or_default();
        return [
            ("python", PYTHON),
            ("node", JAVASCRIPT),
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
    if !yaml_like {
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
