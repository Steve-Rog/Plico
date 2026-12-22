//! Which addresses a link preview may contact. Previews must never reach the user's own machine or
//! network: a copied link could point at a router page, an intranet tool or a local dev server.
//! The host is checked as written, and again after DNS resolution (see `fetch::PublicResolver`), so
//! a public name that resolves to a private address is refused too.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use crate::clipboard::secrets::is_jwt_header;

/// Whether a URL may be fetched for a preview: http(s), default port, a host that is not local, and
/// nothing in it that looks like a secret.
pub fn is_url_allowed(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if url.port().is_some_and(|port| port != 80 && port != 443) {
        return false;
    }
    if is_credential_link(url) {
        return false;
    }

    match url.host() {
        Some(Host::Domain(domain)) => is_public_domain(domain),
        Some(Host::Ipv4(ip)) => is_public_ip(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => is_public_ip(IpAddr::V6(ip)),
        None => false,
    }
}

/// Checks the URL itself for credentials or one-time actions without applying network policy.
pub(crate) fn is_credential_link(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some() || carries_secret(url)
}

/// Query / fragment parameter names that carry a credential or a one-time code.
const SECRET_PARAMS: [&str; 28] = [
    "access_token",
    "api_key",
    "apikey",
    "auth",
    "authorization",
    "code",
    "id_token",
    "jwt",
    "key",
    "magic",
    "nonce",
    "oobcode",
    "otp",
    "pass",
    "passwd",
    "password",
    "pwd",
    "refresh_token",
    "reset",
    "secret",
    "session",
    "sessionid",
    "sid",
    "sig",
    "signature",
    "ticket",
    "token",
    "verify",
];

/// Words in a parameter name that always mean a secret (`reset_token`, `client_secret`, …).
const SECRET_PARAM_PARTS: [&str; 5] = ["token", "secret", "password", "signature", "otp"];

/// Path words of one-time links: opening them can use the link up or perform the action.
const ONE_TIME_PATH_WORDS: [&str; 12] = [
    "activate",
    "confirm",
    "invite",
    "magic",
    "one-time",
    "onetime",
    "otp",
    "passwordless",
    "reset",
    "unsubscribe",
    "verify",
    "verification",
];

/// Whether the link looks like a credential, a signed URL or a one-time link (password reset,
/// magic sign-in, e-mail confirmation, unsubscribe). Fetching it would send the secret to the site
/// and could use the link up before the user opens it.
fn carries_secret(url: &Url) -> bool {
    let fragment_pairs = url
        .fragment()
        .map(|fragment| url::form_urlencoded::parse(fragment.as_bytes()).collect::<Vec<_>>())
        .unwrap_or_default();
    let has_secret_param = url
        .query_pairs()
        .chain(fragment_pairs)
        .any(|(name, value)| is_secret_param(&name) || looks_like_jwt(&value));
    if has_secret_param {
        return true;
    }

    url.path_segments().is_some_and(|mut segments| {
        segments.any(|segment| {
            looks_like_jwt(segment)
                || segment
                    .to_ascii_lowercase()
                    .split(['-', '_', '.'])
                    .any(|part| ONE_TIME_PATH_WORDS.contains(&part))
        })
    })
}

fn is_secret_param(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SECRET_PARAMS.contains(&name.as_str())
        || SECRET_PARAM_PARTS.iter().any(|part| name.contains(part))
        // Signed cloud-storage URLs (S3, GCS).
        || name.starts_with("x-amz-")
        || name.starts_with("x-goog-")
}

/// A JSON Web Token: three parts, the first one a token header.
fn looks_like_jwt(value: &str) -> bool {
    value.split('.').count() == 3 && value.split('.').next().is_some_and(is_jwt_header)
}

/// Names that only exist on the local machine or network.
fn is_public_domain(domain: &str) -> bool {
    let domain = domain.trim_end_matches('.').to_ascii_lowercase();
    if !domain.contains('.') {
        return false;
    }

    // Single-label names (`localhost`, `router`) are refused above.
    const LOCAL_SUFFIXES: [&str; 5] = [".local", ".localhost", ".internal", ".lan", ".home.arpa"];
    !LOCAL_SUFFIXES.iter().any(|suffix| domain.ends_with(suffix))
}

/// Whether an address is on the public internet.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_multicast()
        || a == 0
        || a >= 240
        // 100.64.0.0/10 carrier-grade NAT
        || (a == 100 && (64..=127).contains(&b))
        // 192.0.0.0/24 protocol assignments
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15 benchmarking
        || (a == 198 && (b == 18 || b == 19)))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }

    let segments = ip.segments();
    let embedded = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    };

    // Forms that carry an IPv4 address: judged by that address.
    // ::a.b.c.d (IPv4-compatible, deprecated) and 64:ff9b::/96 (NAT64).
    if segments[..6] == [0; 6] && !ip.is_unspecified() && !ip.is_loopback() {
        return is_public_v4(embedded(segments[6], segments[7]));
    }
    if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return is_public_v4(embedded(segments[6], segments[7]));
    }
    // 2002::/16 (6to4): the IPv4 address follows the prefix.
    if segments[0] == 0x2002 {
        return is_public_v4(embedded(segments[1], segments[2]));
    }

    let first = segments[0];
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        // fc00::/7 unique local
        || (first & 0xfe00) == 0xfc00
        // fe80::/10 link-local
        || (first & 0xffc0) == 0xfe80
        // fec0::/10 site-local (deprecated, still routed inside some networks)
        || (first & 0xffc0) == 0xfec0
        // 64:ff9b:1::/48 local-use NAT64
        || (first == 0x64 && segments[1] == 0xff9b && segments[2] == 1)
        // 2001::/32 Teredo (hides an IPv4 address) and 2001:db8::/32 documentation
        || (first == 0x2001 && (segments[1] == 0 || segments[1] == 0x0db8)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed(url: &str) -> bool {
        is_url_allowed(&Url::parse(url).unwrap())
    }

    #[test]
    fn public_web_pages_are_allowed() {
        assert!(allowed("https://www.futbin.com/27/players"));
        assert!(allowed("http://example.com:80/page"));
        assert!(allowed("https://93.184.215.14/"));
    }

    #[test]
    fn local_and_private_targets_are_refused() {
        for url in [
            "http://localhost:3000/",
            "http://localhost/",
            "http://router/",
            "http://printer.local/",
            "http://app.localhost/",
            "http://nas.lan/",
            "http://127.0.0.1/",
            "http://10.0.0.5/",
            "http://172.16.4.1/",
            "http://192.168.1.1/admin",
            "http://169.254.169.254/latest/meta-data",
            "http://100.64.1.1/",
            "http://0.0.0.0/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://[fe80::1]/",
            "http://[::ffff:192.168.1.1]/",
            "http://[::192.168.1.1]/",
            "http://[64:ff9b::c0a8:101]/",
            "http://[64:ff9b:1::1]/",
            "http://[2002:c0a8:101::1]/",
            "http://[2002:7f00:1::]/",
            "http://[fec0::1]/",
            "http://[2001:0:4136:e378::1]/",
        ] {
            assert!(!allowed(url), "should refuse {url}");
        }
    }

    #[test]
    fn public_addresses_inside_ipv6_forms_are_allowed() {
        // 93.184.215.14 through NAT64 and 6to4, and an ordinary global address.
        assert!(allowed("http://[64:ff9b::5db8:d70e]/"));
        assert!(allowed("http://[2002:5db8:d70e::1]/"));
        assert!(allowed("http://[2606:4700:4700::1111]/"));
    }

    #[test]
    fn ordinary_links_with_parameters_keep_their_preview() {
        assert!(allowed("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s"));
        assert!(allowed("https://www.amazon.it/dp/B0C1234?ref=nav&th=1"));
        assert!(allowed("https://www.google.com/search?q=plico+clipboard"));
        assert!(allowed("https://example.com/article#section-2"));
        assert!(allowed("https://github.com/Steve-Rog/Plico/pull/12"));
        assert!(allowed("https://example.com/blog/how-to-confirmation-bias"));
    }

    #[test]
    fn secret_and_one_time_links_are_refused() {
        for url in [
            "https://example.com/reset?token=abc123",
            "https://example.com/auth/callback?code=4/0AX4XfWh&state=xyz",
            "https://app.example.com/#access_token=ya29.a0Af&token_type=Bearer",
            "https://example.com/login?reset_token=abc",
            "https://example.com/api?client_secret=s3cr3t",
            "https://bucket.s3.amazonaws.com/file.pdf?X-Amz-Signature=deadbeef&X-Amz-Expires=300",
            "https://storage.googleapis.com/b/o?X-Goog-Signature=abc",
            "https://acct.blob.core.windows.net/c/f?sv=2022&sig=abc%3D",
            "https://example.com/password/reset/9f8e7d6c",
            "https://example.com/account/verify-email/abc",
            "https://example.com/unsubscribe/12345",
            "https://example.com/magic-link/abc",
            "https://example.com/confirm/abc",
            "https://example.com/s/eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl",
            "https://example.com/?jwt=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl",
            "https://example.com/__/auth/action?mode=resetPassword&oobCode=abc",
        ] {
            assert!(!allowed(url), "should refuse {url}");
        }
    }

    #[test]
    fn other_schemes_ports_and_credentials_are_refused() {
        assert!(!allowed("ftp://example.com/file"));
        assert!(!allowed("file:///etc/passwd"));
        assert!(!allowed("https://example.com:8443/"));
        assert!(!allowed("https://user:secret@example.com/"));
    }
}
