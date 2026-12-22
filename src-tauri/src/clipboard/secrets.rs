//! High-confidence key / token detection.
//!
//! The rules are deliberately conservative: only content with a fixed prefix, a standard structure
//! or a clear private-key boundary, so long text, colors, file paths, etc. are not taken for
//! credentials.

use regex::Regex;
use std::sync::OnceLock;

/// Whether the text contains a high-confidence secret/token (then the item is sensitive, or not
/// stored at all when collecting secrets is off).
pub fn contains_secret(text: &str) -> bool {
    let value = text.trim();
    if value.is_empty() {
        return false;
    }

    has_private_key_block(value)
        || has_known_prefixed_token(value)
        || has_sk_key(value)
        || has_aws_access_key(value)
        || has_jwt(value)
        || has_labeled_secret(value)
}

/// Detects credential-bearing links in the plain form of a clipboard payload.
pub(crate) fn has_credential_link(text: &str) -> bool {
    let plain = text.trim();
    if !plain.chars().any(char::is_whitespace)
        && url::Url::parse(plain)
            .is_ok_and(|url| super::link_preview::policy::is_credential_link(&url))
    {
        return true;
    }

    plain.split_whitespace().any(|token| {
        let unwrapped = token.trim_matches(['(', ')', '<', '>', '"', '\'']);
        let unwrapped = unwrapped
            .strip_prefix('[')
            .and_then(|inside| inside.strip_suffix(']'))
            .unwrap_or(unwrapped);
        is_credential_url(token) || (token != unwrapped && is_credential_url(unwrapped))
    })
}

/// Parses a possible link without making a network request. Try the intact token before
/// removing surrounding punctuation, since brackets can be part of an IPv6 URL.
fn is_credential_url(token: &str) -> bool {
    let parsed = if token
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."))
    {
        url::Url::parse(&format!("https://{token}"))
    } else if token.contains("://") {
        url::Url::parse(token)
    } else {
        return false;
    };
    parsed.is_ok_and(|url| super::link_preview::policy::is_credential_link(&url))
}

/// Detects PEM/OpenSSH private key blocks, so a whole private key is not stored as plain text.
fn has_private_key_block(text: &str) -> bool {
    static PRIVATE_KEY_RE: OnceLock<Regex> = OnceLock::new();
    PRIVATE_KEY_RE
        .get_or_init(|| {
            Regex::new(r"-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----").expect("valid regex")
        })
        .is_match(text)
}

/// Detects tokens with a provider's own prefix.
fn has_known_prefixed_token(text: &str) -> bool {
    static PREFIXED_TOKEN_RE: OnceLock<Regex> = OnceLock::new();
    PREFIXED_TOKEN_RE
        .get_or_init(|| {
            Regex::new(
                r"(?x)
                (?i:
                    \bgh[pousr]_[A-Za-z0-9_]{36,}\b
                  | \bgithub_pat_[A-Za-z0-9_]{40,}\b
                  | \bxox[baprs]-[A-Za-z0-9-]{20,}\b
                  | \b(?:api|access|refresh|secret)[_-]?token_[A-Za-z0-9_-]{24,}\b
                )
                | \b[sr]k_(?:live|test)_[A-Za-z0-9]{24,}\b
                | \bglpat-[A-Za-z0-9_-]{20,}
                | \bnpm_[A-Za-z0-9]{36,}\b
                # Google: exactly 35 characters, so a longer encoded blob does not match.
                | \bAIza[A-Za-z0-9_-]{35}(?:[^A-Za-z0-9_-]|$)
                ",
            )
            .expect("valid regex")
        })
        .is_match(text)
}

/// Detects `sk-` keys (OpenAI, Anthropic, OpenRouter…). Ticket numbers and branch names share the
/// prefix (`SK-2342-fix-login-button-…`), so the prefix must be lowercase and the rest must hold
/// a random-looking run: 16 or more letters and digits in a row, with at least one of each.
fn has_sk_key(text: &str) -> bool {
    static SK_KEY_RE: OnceLock<Regex> = OnceLock::new();
    SK_KEY_RE
        .get_or_init(|| Regex::new(r"\bsk-[A-Za-z0-9_-]{32,}\b").expect("valid regex"))
        .find_iter(text)
        .any(|key| {
            key.as_str().split(['-', '_']).any(|run| {
                run.len() >= 16
                    && run.bytes().any(|byte| byte.is_ascii_digit())
                    && run.bytes().any(|byte| byte.is_ascii_alphabetic())
            })
        })
}

/// Detects AWS access key ids. Secret access keys have no fixed prefix and would cause false
/// positives on their own, so they are not detected.
fn has_aws_access_key(text: &str) -> bool {
    static AWS_KEY_RE: OnceLock<Regex> = OnceLock::new();
    AWS_KEY_RE
        .get_or_init(|| Regex::new(r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b").expect("valid regex"))
        .is_match(text)
}

/// Detects a complete JWT: three base64url parts, the decoded header has the usual typ/alg fields.
fn has_jwt(text: &str) -> bool {
    static JWT_RE: OnceLock<Regex> = OnceLock::new();
    JWT_RE
        .get_or_init(|| {
            Regex::new(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b")
                .expect("valid regex")
        })
        .is_match(text)
}

/// Detects secret assignments with an explicit field name. An optional closing quote is allowed
/// between the name and the separator, for JSON / quoted config (`"api_key": "..."`,
/// `'secret_key': '...'`).
fn has_labeled_secret(text: &str) -> bool {
    static LABELED_SECRET_RE: OnceLock<Regex> = OnceLock::new();
    LABELED_SECRET_RE
        .get_or_init(|| {
            Regex::new(
                r#"(?ix)
                \b
                (?:api[_-]?key|secret[_-]?key|client[_-]?secret|access[_-]?token|refresh[_-]?token|auth[_-]?token|bearer)
                \b
                ['"]?\s*[:=]\s*
                ['"]?
                [A-Za-z0-9][A-Za-z0-9._~+/=-]{23,}
                ['"]?
                "#,
            )
            .expect("valid regex")
        })
        .is_match(text)
}

#[cfg(test)]
mod tests {
    use super::contains_secret;

    #[test]
    fn detects_known_prefixed_tokens() {
        let github_token = ["ghp", "_abcdefghijklmnopqrstuvwxyzABCDE1234567890"].concat();
        let openai_token = ["sk-proj", "-abcdefghijklmnopqrstuvwxyzABCDE1234567890"].concat();
        let slack_token = ["xoxb", "-123456789012-abcdefABCDEFabcdefABCDEF"].concat();

        assert!(contains_secret(&github_token));
        assert!(contains_secret(&openai_token));
        assert!(contains_secret(&slack_token));
    }

    #[test]
    fn detects_tokens_of_other_providers() {
        // Split, so secret scanning does not take the fixtures for real keys.
        let stripe_live = ["sk_", "live_", "abcdefghijklmnopqrstuvwx"].concat();
        let stripe_restricted = ["rk_", "test_", "abcdefghijklmnopqrstuvwx"].concat();
        let gitlab = ["glpat", "-abcdefghijklmnopqrs-"].concat();
        let npm = ["npm", "_abcdefghijklmnopqrstuvwxyz0123456789"].concat();
        let google = ["AIza", "SyabcdefghijklmnopqrstuvwxyzABCDEF-"].concat();

        for token in [stripe_live, stripe_restricted, gitlab, npm, google] {
            assert!(contains_secret(&token), "{token}");
            assert!(contains_secret(&format!("key: {token}, then text")));
        }
    }

    #[test]
    fn ignores_lookalikes_of_provider_tokens() {
        // Part of a longer encoded blob, not a key of its own. Split like the fixtures above.
        let blob = ["AIza", &"Sy0".repeat(20)].concat();
        for text in [
            blob.as_str(),
            "sk_live_mode",
            "glpat-docs",
            "npm_config_registry_and_other_environment_variables",
            "npm_lifecycle_event",
            "AIza is how Google keys start",
            "aizasyabcdefghijklmnopqrstuvwxyzabcdefg",
        ] {
            assert!(!contains_secret(text), "{text}");
        }
    }

    #[test]
    fn ignores_ticket_numbers_and_branch_names() {
        for text in [
            "SK-2342",
            "sk-2342",
            "SK-2342-fix-login-button-on-the-mobile-home-page",
            "feature/sk-2342-fix-login-button-on-the-mobile-home-page",
            "sk-2342_internationalization_of_the_settings_page",
            "https://example.com/browse/SK-2342-fix-login-button-on-the-home-page",
        ] {
            assert!(!contains_secret(text), "{text}");
        }
    }

    #[test]
    fn detects_every_kind_of_sk_key() {
        // Split, so secret scanning does not take the fixtures for real keys.
        let hex = "0123456789abcdef0123456789abcdef";
        let plain = ["sk", "-", hex].concat();
        let versioned = ["sk", "-or-v1-", hex, hex].concat();
        let dashed = [
            "sk",
            "-ant-api03-",
            "aB3dE6gH9jK2mN5pQ8-sT1_vW4xY7zA0bC3dE6fG9h",
        ]
        .concat();

        for key in [plain, versioned, dashed] {
            assert!(contains_secret(&key), "{key}");
            assert!(contains_secret(&format!("SK-2342 key: {key}, then text")));
        }
    }

    #[test]
    fn detects_private_keys_aws_keys_and_jwt() {
        let aws_key = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let private_key = [
            "-----BEGIN ",
            "OPENSSH PRIVATE KEY",
            "-----\nabc\n-----END OPENSSH PRIVATE KEY-----",
        ]
        .concat();
        let jwt = [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            ".eyJzdWIiOiIxMjM0NTY3ODkwIn0",
            ".SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
        ]
        .concat();

        assert!(contains_secret(&private_key));
        assert!(contains_secret(&aws_key));
        assert!(contains_secret(&jwt));
    }

    #[test]
    fn detects_labeled_secrets() {
        let labeled_secret = ["client", "_secret = abcdefghijklmnopqrstuvwxyz123456"].concat();
        let bearer_token = ["Authorization bearer", ": abcdefghijklmnopqrstuvwxyz123456"].concat();

        assert!(contains_secret(&labeled_secret));
        assert!(contains_secret(&bearer_token));
    }

    #[test]
    fn detects_labeled_secrets_with_quoted_keys() {
        // Quoted field names (JSON): the closing quote between label and separator used to break
        // the regex. The value is an obvious fake (no provider prefix), only to trigger
        // has_labeled_secret.
        let json_double = r#"{"api_key": "dummy_secret_value_abcdefghijklmnopqr"}"#;
        assert!(contains_secret(json_double));

        let single_quoted_key = r#"'secret_key': "abcdefghijklmnopqrstuvwxyz12345678""#;
        assert!(contains_secret(single_quoted_key));

        // Single-quoted key + single-quoted value (some shell / dotenv styles).
        let single_quoted_both = r#"'access_token': 'abcdefghijklmnopqrstuvwxyz123456'"#;
        assert!(contains_secret(single_quoted_both));
    }

    #[test]
    fn ignores_ordinary_text_and_short_codes() {
        assert!(!contains_secret(
            "这是一个普通剪贴板文本，包含 token 这个单词。"
        ));
        assert!(!contains_secret("验证码 123456"));
        assert!(!contains_secret("https://example.com/path/to/resource"));
        assert!(!contains_secret(
            "AKIA is just a word without enough characters"
        ));
    }
}
