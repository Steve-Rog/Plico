//! High-confidence key / token detection.
//!
//! The rules are deliberately conservative: only content with a fixed prefix, a standard structure
//! or a clear private-key boundary, so long text, colors, file paths, etc. are not taken for
//! credentials.

use std::sync::OnceLock;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use regex::Regex;

/// Whether the text contains a high-confidence secret/token (then the item is sensitive, or not
/// stored at all when collecting secrets is off).
pub fn contains_secret(text: &str) -> bool {
    let value = text.trim();
    if value.is_empty() {
        return false;
    }

    has_private_key_block(value)
        || has_known_prefixed_token(value)
        || has_provider_key(value)
        || has_sk_key(value)
        || has_aws_access_key(value)
        || has_jwt(value)
        || has_labeled_secret(value)
        || has_authorization_header(value)
        || has_url_password(value)
        || has_curl_password(value)
        || has_labeled_password(value)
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

/// Detects PEM / OpenSSH / PGP / PuTTY private key blocks, so a whole private key is not stored as plain text.
fn has_private_key_block(text: &str) -> bool {
    static PRIVATE_KEY_RE: OnceLock<Regex> = OnceLock::new();
    PRIVATE_KEY_RE
        .get_or_init(|| {
            Regex::new(
                r"-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY(?: BLOCK)?-----|PuTTY-User-Key-File-\d",
            )
            .expect("valid regex")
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
                )
                | (?P<named>\b(?i:api|access|refresh|secret)[_-]?(?i:token)_[A-Za-z0-9_-]{24,}\b)
                | \b[sr]k_(?:live|test)_[A-Za-z0-9]{24,}\b
                | \bgl(?:pat|dt|rt|ptt|cbt)-[A-Za-z0-9_-]{20,}
                | \bnpm_[A-Za-z0-9]{36,}\b
                # Google: exactly 35 characters, so a longer encoded blob does not match.
                | \bAIza[A-Za-z0-9_-]{35}(?:[^A-Za-z0-9_-]|$)
                ",
            )
            .expect("valid regex")
        })
        .captures_iter(text)
        .any(|found| {
            // `access_token_expiration_time_in_seconds` is a name, not a token.
            let is_name = found
                .name("named")
                .is_some_and(|token| !has_letter_and_digit(token.as_str()));
            !is_name && !has_filler(&found[0])
        })
}

/// Detects keys of other services by their fixed prefix, and webhook addresses, which let anyone
/// who has them post. Lengths are at or just under the ones each service uses.
fn has_provider_key(text: &str) -> bool {
    static PROVIDER_KEY_RE: OnceLock<Regex> = OnceLock::new();
    PROVIDER_KEY_RE
        .get_or_init(|| {
            Regex::new(
                r"(?x)
                \b(?:
                    # Slack app and rotating tokens
                    xapp-\d-[A-Za-z0-9-]{20,}
                  | xoxe(?:\.xox[bp])?-[A-Za-z0-9-]{20,}
                    # AI services: Groq, xAI, Perplexity, Hugging Face, Replicate
                  | gsk_[A-Za-z0-9]{40,}
                  | xai-[A-Za-z0-9]{60,}
                  | pplx-[A-Za-z0-9]{40,}
                  | hf_[A-Za-z0-9]{30,}
                  | r8_[A-Za-z0-9]{35,}
                    # Google OAuth: client secret, access token
                  | GOCSPX-[A-Za-z0-9_-]{20,}
                  | ya29\.[A-Za-z0-9_-]{30,}
                    # Hosting and data: DigitalOcean, Supabase, Tailscale, Docker, PyPI
                  | do[opr]_v1_[a-f0-9]{64}
                  | sbp_[a-f0-9]{40}
                  | sb_secret_[A-Za-z0-9_-]{20,}
                  | tskey-[a-z]+-[A-Za-z0-9-]{20,}
                  | dckr_pat_[A-Za-z0-9_-]{20,}
                  | pypi-[A-Za-z0-9_-]{50,}
                    # Payments, shops, mail: Stripe webhooks, Shopify, SendGrid
                  | whsec_[A-Za-z0-9+/]{24,}
                  | shp(?:at|ca|pa|ss)_[a-fA-F0-9]{32}
                  | SG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{32,}
                    # Work tools: Linear, Notion, Figma, Atlassian, Postman
                  | lin_(?:api|oauth)_[A-Za-z0-9]{32,}
                  | (?:ntn|secret)_[A-Za-z0-9]{40,}
                  | figd_[A-Za-z0-9_-]{32,}
                  | ATATT3[A-Za-z0-9_=-]{50,}
                  | PMAK-[a-f0-9]{24}-[a-f0-9]{34}
                    # Monitoring: Sentry, New Relic, Grafana
                  | sntry[su]_[A-Za-z0-9+/=_-]{40,}
                  | NRAK-[A-Z0-9]{27}
                  | glsa_[A-Za-z0-9_]{32,}
                    # Telegram bots, age keys, wallet private keys, Azure connection strings
                  | \d{8,10}:AA[A-Za-z0-9_-]{33}
                  | AGE-SECRET-KEY-1[A-Z0-9]{50,}
                  | [xyz]prv[1-9A-HJ-NP-Za-km-z]{100,}
                  | (?:AccountKey|SharedAccessKey)=[A-Za-z0-9+/]{40,}
                    # Webhooks: Slack, Discord
                  | hooks\.slack\.com/(?:services|workflows|triggers)/[A-Za-z0-9/_-]{20,}
                  | discord(?:app)?\.com/api/webhooks/\d+/[A-Za-z0-9_-]{40,}
                )
                ",
            )
            .expect("valid regex")
        })
        .find_iter(text)
        .any(|key| !has_filler(key.as_str()))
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

/// Detects a JSON Web Token: three base64url parts, the first one a real token header.
fn has_jwt(text: &str) -> bool {
    jwt_shape()
        .captures_iter(text)
        .any(|token| is_jwt_header(&token[1]))
}

/// Text in the shape of a token, real or not; the first group is the header.
fn jwt_shape() -> &'static Regex {
    static JWT_RE: OnceLock<Regex> = OnceLock::new();
    JWT_RE.get_or_init(|| {
        Regex::new(r"\b(eyJ[A-Za-z0-9_-]{8,})\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b")
            .expect("valid regex")
    })
}

/// Whether the text was taken for a secret only because Plico up to 1.7.0 did not check the header
/// of a token: it has the shape of one, and nothing in it is a credential.
pub(crate) fn is_false_token(text: &str) -> bool {
    jwt_shape().is_match(text) && !contains_secret(text) && !has_credential_link(text)
}

/// Whether a base64url part is the header of a JSON Web Token: an object that names its `alg`, as
/// the standard asks. Shop and tracking links carry other data in the same three-part shape
/// (Amazon's `dib=eyJ2IjoiMSJ9.….…`, whose first part is only `{"v":"1"}`).
pub(super) fn is_jwt_header(part: &str) -> bool {
    URL_SAFE_NO_PAD
        .decode(part)
        .ok()
        .and_then(|json| serde_json::from_slice::<serde_json::Value>(&json).ok())
        .is_some_and(|header| header.get("alg").is_some_and(serde_json::Value::is_string))
}

/// Detects secret assignments with an explicit field name, also with a prefix
/// (`OPENAI_API_KEY=…`) or in JSON / quoted config (`"api_key": "..."`). The value must look like
/// data: names, calls, file names and values to fill in are left alone. The bare words `token` and
/// `secret` do not count as parameters of a link, where they often are not credentials.
fn has_labeled_secret(text: &str) -> bool {
    static LABELED_SECRET_RE: OnceLock<Regex> = OnceLock::new();
    LABELED_SECRET_RE
        .get_or_init(|| {
            Regex::new(
                r#"(?ix)
                (?:
                    (?:api|secret|private|encryption|signing|secret[_-]?access)[_-]?key
                  | (?:client|app|consumer|signing|webhook)[_-]?secret
                  | (?:access|refresh|auth|api|bot)[_-]?token
                  | \bbearer
                  | (?:^|[^a-z0-9_?&-])(?:token|secret)
                )
                ['"]?\s*(?::=|=>|[:=])\s*
                (?P<quote>['"])?
                (?P<value>[a-z0-9][a-z0-9._~+/=-]{15,})
                "#,
            )
            .expect("valid regex")
        })
        .captures_iter(text)
        .any(|found| {
            let value = &found["value"];
            let is_data =
                has_letter_and_digit(value) || (found.name("quote").is_some() && value.len() >= 24);
            let is_call = found
                .get(0)
                .is_some_and(|whole| text[whole.end()..].starts_with('('));

            is_data
                && !is_call
                && !is_placeholder(value)
                && !is_code_reference(value)
                && !is_file_name(value)
        })
}

/// Detects the credentials of an HTTP request: `Bearer <token>` and `Authorization: Basic <…>`.
fn has_authorization_header(text: &str) -> bool {
    static BEARER_RE: OnceLock<Regex> = OnceLock::new();
    static BASIC_RE: OnceLock<Regex> = OnceLock::new();

    BEARER_RE
        .get_or_init(|| {
            Regex::new(r"(?i)\bbearer\s+([A-Za-z0-9._~+/=-]{20,})").expect("valid regex")
        })
        .captures_iter(text)
        .any(|token| has_letter_and_digit(&token[1]))
        || BASIC_RE
            .get_or_init(|| {
                Regex::new(r#"(?i)\bauthorization['"]?\s*[:=]\s*['"]?basic\s+[A-Za-z0-9+/]{8,}"#)
                    .expect("valid regex")
            })
            .is_match(text)
}

/// Detects a password inside an address, such as a database connection string
/// (`postgres://user:password@host`). Placeholders and the defaults of local setups, where the
/// password repeats the user name, are left alone.
fn has_url_password(text: &str) -> bool {
    static URL_PASSWORD_RE: OnceLock<Regex> = OnceLock::new();
    URL_PASSWORD_RE
        .get_or_init(|| {
            Regex::new(r"(?i)\b[a-z][a-z0-9+.-]*://([^\s/?#:@]*):([^\s/?#@\[\]]+)@[^\s/?#@]")
                .expect("valid regex")
        })
        .captures_iter(text)
        .any(|url| !is_placeholder(&url[2]) && url[1] != url[2])
}

/// Detects `curl -u user:password`.
fn has_curl_password(text: &str) -> bool {
    static CURL_PASSWORD_RE: OnceLock<Regex> = OnceLock::new();
    CURL_PASSWORD_RE
        .get_or_init(|| {
            Regex::new(r#"\bcurl\b[^\n]*\s(?:-u|--user)[\s=]+['"]?[^\s:'"]+:([^\s'"]+)"#)
                .expect("valid regex")
        })
        .captures_iter(text)
        .any(|user| !is_placeholder(&user[1]))
}

/// Detects a password next to its name (`DB_PASSWORD=…`, `"password": "…"`, `Password: …`). The
/// value must mix letters and digits, so prose, types and references in code are left alone.
fn has_labeled_password(text: &str) -> bool {
    static LABELED_PASSWORD_RE: OnceLock<Regex> = OnceLock::new();
    LABELED_PASSWORD_RE
        .get_or_init(|| {
            Regex::new(
                r#"(?ix)
                (?:password|passwd|passphrase|pwd)
                ['"]?\s*(?::=|=>|[:=])\s*
                (?:
                    "(?P<double>[^"\s]{8,})"
                  | '(?P<single>[^'\s]{8,})'
                  | (?P<bare>[^\s'"`;,&<>(){}\[\]]{8,})(?:[\s'"`;,&]|$)
                )
                "#,
            )
            .expect("valid regex")
        })
        .captures_iter(text)
        .any(|found| {
            if let Some(bare) = found.name("bare") {
                return is_password_value(bare.as_str()) && !is_code_reference(bare.as_str());
            }

            found
                .name("double")
                .or_else(|| found.name("single"))
                .is_some_and(|quoted| is_password_value(quoted.as_str()))
        })
}

fn is_password_value(value: &str) -> bool {
    has_letter_and_digit(value)
        && !value.contains("://")
        && !is_path(value)
        && !is_placeholder(value)
}

/// `PWD=/Users/me/project2`: in a shell the name means the current folder.
fn is_path(value: &str) -> bool {
    value.starts_with(['/', '~']) || value.get(1..3).is_some_and(|start| start == ":\\")
}

fn has_letter_and_digit(value: &str) -> bool {
    value.bytes().any(|byte| byte.is_ascii_digit()) && value.chars().any(char::is_alphabetic)
}

/// A value to fill in, as in documentation and config templates: `${DB_PASSWORD}`, `<password>`,
/// `{{ password }}`, `$PASSWORD`, `your-api-key-here`, `%s`, `****`, or just the word.
fn is_placeholder(value: &str) -> bool {
    const WORDS: [&str; 6] = ["password", "passwd", "pass", "pwd", "secret", "changeme"];

    let is_variable = value.strip_prefix('$').is_some_and(|name| {
        name.starts_with(['{', '('])
            || (!name.is_empty()
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_uppercase() || byte == b'_'))
    });
    let starts_with_hint = ["your", "example", "replace", "insert"].iter().any(|hint| {
        value
            .get(..hint.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(hint))
    });

    // `"sha256_password"`: the name of a field or a method.
    is_variable
        || starts_with_hint
        || value.ends_with("_password")
        || has_filler(value)
        || value.starts_with(['<', '{', '['])
        || value.starts_with("%s")
        || value
            .chars()
            .all(|char| matches!(char, '*' | 'x' | 'X' | '.' | '•'))
        || WORDS.iter().any(|word| value.eq_ignore_ascii_case(word))
}

/// Eight or more equal characters in a row (`xxxxxxxx`, `00000000`): documentation, not a key.
fn has_filler(value: &str) -> bool {
    let mut previous = None;
    let mut run = 0;

    value.chars().any(|char| {
        run = if previous == Some(char) { run + 1 } else { 1 };
        previous = Some(char);
        run >= 8
    })
}

/// `certs/production/server2.pem`: where a key is, not the key.
fn is_file_name(value: &str) -> bool {
    const EXTENSIONS: [&str; 10] = [
        "pem", "key", "crt", "p8", "p12", "json", "yml", "yaml", "txt", "env",
    ];

    value
        .rsplit_once('.')
        .is_some_and(|(_, extension)| EXTENSIONS.contains(&extension))
}

/// `process.env.DB_PASSWORD_2`: names joined by dots, not a value.
fn is_code_reference(value: &str) -> bool {
    value.contains('.')
        && value.split('.').all(|name| {
            name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}

#[cfg(test)]
mod tests {
    use super::{contains_secret, has_credential_link, is_false_token};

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
    fn ignores_shop_links_that_look_like_tokens() {
        // Same shape as Amazon's `dib` parameter: the first part is `{"v":"1"}`.
        let link = [
            "https://www.amazon.it/Example-Product/dp/B000000000/ref=sr_1_4_sspa?crid=ABC123DEF456",
            "&dib=eyJ2IjoiMSJ9.E7KULsyntheticsyntheticsynthetic-1234567890_abc",
            ".4erNsyntheticsynthetic1234&dib_tag=se&keywords=example&qid=1700000000",
            "&sr=8-4-spons&aref=1Example9&sp_csd=d2lkZ2V0TmFtZT1zcF9hdGY&th=1",
        ]
        .concat();

        assert!(!contains_secret(&link));
        assert!(!has_credential_link(&link));
        assert!(is_false_token(&link));
        assert!(!is_false_token("https://example.com/path"));
    }

    #[test]
    fn detects_tokens_inside_links() {
        let jwt = [
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9",
            ".eyJzdWIiOiIxMjM0NTY3ODkwIn0",
            ".SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c",
        ]
        .concat();
        let link = format!("https://example.com/open?data={jwt}");

        assert!(contains_secret(&link));
        assert!(has_credential_link(&link));
    }

    // The fixtures below are split, so secret scanning does not take them for real credentials.

    #[test]
    fn detects_authorization_headers() {
        for text in [
            ["Authorization: Bearer ", "abcdefghij0123456789klmn"].concat(),
            ["curl -H 'authorization: bearer ", "abc.def-0123456789_xyz'"].concat(),
            ["Authorization: Basic ", "Zml4dHVyZTpmaXh0dXJl"].concat(),
        ] {
            assert!(contains_secret(&text), "{text}");
        }
        for text in [
            "The bearer of this letter is a friend",
            "Authorization: Bearer <token>",
            "Authorization: Bearer $TOKEN",
            "bearer authentication-and-authorization",
            "Basic information about the project",
        ] {
            assert!(!contains_secret(text), "{text}");
        }
    }

    #[test]
    fn detects_passwords_in_addresses() {
        for text in [
            [
                "postgres://",
                "admin:",
                "fixture-one",
                "@db.example.com:5432/app",
            ]
            .concat(),
            ["redis://", ":", "fixture-two", "@cache.example.com"].concat(),
            ["DATABASE_URL=mysql://", "app:", "fixture3", "@10.0.0.1/app"].concat(),
        ] {
            assert!(contains_secret(&text), "{text}");
        }
        for text in [
            "postgres://user:password@localhost:5432/app",
            "postgres://postgres:postgres@localhost/app",
            "postgres://app:${DB_PASSWORD}@db.example.com/app",
            "postgres://app:<password>@db.example.com/app",
            "postgresql://[user[:password]@][host][:port][/dbname]",
            "https://example.com:8080/@user/post",
            "https://example.com:8080?email=someone@example.com",
            "ssh://git@example.com:22/repo.git",
            "git@github.com:Steve-Rog/Plico.git",
        ] {
            assert!(!contains_secret(text), "{text}");
        }
    }

    #[test]
    fn detects_labeled_passwords() {
        for text in [
            ["DB_PASSWORD=", "fixture123"].concat(),
            ["Password: ", "Fixture-2026"].concat(),
            [r#"{"password": ""#, r#"f1xture$(value)"}"#].concat(),
            ["Server=db;Uid=app;Pwd=", "fixture99;"].concat(),
        ] {
            assert!(contains_secret(&text), "{text}");
        }
        for text in [
            "password: string;",
            "Password: obbligatoria, almeno 8 caratteri",
            "const password = getPassword2();",
            "password = process.env.DB_PASSWORD_2",
            "DB_PASSWORD=${DB_PASSWORD_2}",
            "password: \"********\"",
            "Password: https://example.com/reset1",
            "I forgot my password 12345678 times",
            "PWD=/Users/me/project2",
            r#"Sha256Password => "sha256_password""#,
            r"PWD=C:\projects\plico2",
        ] {
            assert!(!contains_secret(text), "{text}");
        }
    }

    #[test]
    fn detects_keys_of_other_services() {
        let hex = "0123456789abcdef".repeat(4);
        let mixed = "aB3dE6gH9jK2mN5pQ8sT1vW4xY7zA5bC3dE6fG9h".repeat(3);
        for (prefix, body) in [
            ("xapp-1-", &mixed[..40]),
            ("xoxe.xoxp-", &mixed[..40]),
            ("gsk_", &mixed[..52]),
            ("xai-", &mixed[..80]),
            ("pplx-", &mixed[..48]),
            ("hf_", &mixed[..34]),
            ("r8_", &mixed[..37]),
            ("GOCSPX-", &mixed[..28]),
            ("ya29.", &mixed[..60]),
            ("dop_v1_", &hex[..64]),
            ("sbp_", &hex[..40]),
            ("sb_secret_", &mixed[..31]),
            ("tskey-auth-", &mixed[..30]),
            ("dckr_pat_", &mixed[..27]),
            ("pypi-", &mixed[..100]),
            ("whsec_", &mixed[..32]),
            ("shpat_", &hex[..32]),
            ("lin_api_", &mixed[..40]),
            ("ntn_", &mixed[..46]),
            ("figd_", &mixed[..40]),
            ("ATATT3", &mixed[..100]),
            ("sntrys_", &mixed[..60]),
            ("glsa_", &mixed[..41]),
            ("123456789:AA", &mixed[..33]),
            ("AccountKey=", &mixed[..86]),
            ("https://hooks.slack.com/services/", &mixed[..40]),
            ("https://discord.com/api/webhooks/1234567890/", &mixed[..68]),
        ] {
            let key = [prefix, body].concat();
            assert!(contains_secret(&key), "{key}");
            assert!(contains_secret(&format!("Use {key} for it")), "{key}");
        }
    }

    #[test]
    fn detects_config_lines_and_commands() {
        let value = "aB3dE6gH9jK2mN5pQ8sT";
        for name in [
            "OPENAI_API_KEY=",
            "export AWS_SECRET_ACCESS_KEY=",
            "apiKey: ",
            "clientSecret := ",
            "'webhook_secret' => '",
            "token: ",
            "JWT\nsecret = ",
        ] {
            let text = [name, value].concat();
            assert!(contains_secret(&text), "{text}");
        }

        let curl = ["curl -s -u ", "admin:", "fixture1", " https://example.com"].concat();
        assert!(contains_secret(&curl));
    }

    #[test]
    fn ignores_code_docs_and_links_about_secrets() {
        for text in [
            "access_token_expiration_time_in_seconds",
            "refreshToken: authenticationResponseRefreshToken,",
            "const accessToken = await getAccessTokenFromStorage2();",
            "api_key = settings.integrations.payments.api_key_v2",
            "api_key == other_value_with_digits_123",
            "OPENAI_API_KEY=your-openai-api-key-goes-here-123",
            "OPENAI_API_KEY=$OPENAI_API_KEY",
            "API_KEY=xxxxxxxxxxxxxxxxxxxxxxxx1",
            "private_key: certs/production/server2.pem",
            "secret: string | undefined; token: number;",
            "hf_hub_download_and_other_functions_of_the_library",
            "https://shop.example/item?token=aB3dE6gH9jK2mN5pQ8sT1vW4",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL0123456789abcdefABCDEF",
            "https://www.google.com/search?q=api+key&sca_esv=0123456789abcdef&ei=aB3dE6gH9jK2",
            "https://docs.google.com/document/d/1aB3dE6gH9jK2mN5pQ8sT1vW4xY7zA0bC3dE6fG9h/edit",
            "commit 0123456789abcdef0123456789abcdef01234567",
            "550e8400-e29b-41d4-a716-446655440000",
            "curl -u user:password https://example.com",
            "curl -u $USER:$TOKEN https://example.com",
            "IT60X0542811101000000123456",
        ] {
            assert!(!contains_secret(text), "{text}");
        }

        let filler = ["sk_", "live_", &"x".repeat(24)].concat();
        assert!(!contains_secret(&filler));
    }

    /// Runs on every copy, so a large one must not take long, even in a debug build.
    #[test]
    #[ignore = "timing, run by hand"]
    fn is_fast_on_large_text() {
        let text = "const value = items.map((item) => item.price * 1.22); // plain text 123\n"
            .repeat(14_000);
        let started = std::time::Instant::now();
        assert!(!contains_secret(&text));
        eprintln!("{} bytes in {:?}", text.len(), started.elapsed());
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
