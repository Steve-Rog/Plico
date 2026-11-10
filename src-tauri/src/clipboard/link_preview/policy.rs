//! Which addresses a link preview may contact. Previews must never reach the user's own machine or
//! network: a copied link could point at a router page, an intranet tool or a local dev server.
//! The host is checked as written, and again after DNS resolution (see `fetch::PublicResolver`), so
//! a public name that resolves to a private address is refused too.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// Whether a URL may be fetched for a preview: http(s), default port, a host that is not local.
pub fn is_url_allowed(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if url.port().is_some_and(|port| port != 80 && port != 443) {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }

    match url.host() {
        Some(Host::Domain(domain)) => is_public_domain(domain),
        Some(Host::Ipv4(ip)) => is_public_ip(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => is_public_ip(IpAddr::V6(ip)),
        None => false,
    }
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

    let first = ip.segments()[0];
    !(ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        // fc00::/7 unique local
        || (first & 0xfe00) == 0xfc00
        // fe80::/10 link-local
        || (first & 0xffc0) == 0xfe80
        // 2001:db8::/32 documentation
        || (first == 0x2001 && ip.segments()[1] == 0x0db8))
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
