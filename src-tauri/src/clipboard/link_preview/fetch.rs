//! Network side of link previews: one GET for the page head, then the image and icon.
//!
//! Every request goes through the same client: only public addresses (checked on the URL, on each
//! redirect and on the resolved IPs), 5 s timeout, no cookies, a generic User-Agent, and bodies read
//! up to a fixed size.

use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect;
use url::Url;

use super::html::{self, PageMetadata};
use super::policy;
use super::sniff;

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_REDIRECTS: usize = 3;
const MAX_HTML_BYTES: usize = 512 * 1024;
const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
const MAX_ICON_BYTES: usize = 256 * 1024;

/// What a fetch found. Images are raw bytes with an extension checked against their content.
pub struct Fetched {
    pub metadata: PageMetadata,
    pub image: Option<(Vec<u8>, &'static str)>,
    pub icon: Option<(Vec<u8>, &'static str)>,
}

/// Fetches the page and its preview image and icon. Fails when the page itself cannot be read;
/// a missing image or icon is not a failure.
pub async fn fetch(url: &Url) -> anyhow::Result<Fetched> {
    if !policy::is_url_allowed(url) {
        anyhow::bail!("address not allowed for previews");
    }

    let client = client()?;
    let html_bytes = get_limited(client, url, MAX_HTML_BYTES, true).await?;
    let html = String::from_utf8_lossy(&html_bytes);
    let metadata = html::extract(&html, url);

    let image = match &metadata.image_url {
        Some(image_url) => fetch_image(client, image_url, MAX_IMAGE_BYTES).await,
        None => None,
    };
    let icon = match &metadata.icon_url {
        Some(icon_url) => fetch_image(client, icon_url, MAX_ICON_BYTES).await,
        None => None,
    };

    Ok(Fetched {
        metadata,
        image,
        icon,
    })
}

async fn fetch_image(
    client: &reqwest::Client,
    url: &Url,
    limit: usize,
) -> Option<(Vec<u8>, &'static str)> {
    if !policy::is_url_allowed(url) {
        return None;
    }
    let bytes = match get_limited(client, url, limit, false).await {
        Ok(bytes) => bytes,
        Err(err) => {
            log::debug!("link preview image skipped: {err}");
            return None;
        }
    };
    let extension = sniff::image_extension(&bytes)?;
    Some((bytes, extension))
}

/// GETs `url` and returns at most `limit` bytes. For the page (`truncate`), a longer body is cut
/// (the head comes first); for images a longer body is refused.
async fn get_limited(
    client: &reqwest::Client,
    url: &Url,
    limit: usize,
    truncate: bool,
) -> anyhow::Result<Vec<u8>> {
    let mut response = client.get(url.clone()).send().await?.error_for_status()?;
    if response
        .content_length()
        .is_some_and(|length| !truncate && length > limit as u64)
    {
        anyhow::bail!("response too large");
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        body.extend_from_slice(&chunk);
        if body.len() > limit {
            if truncate {
                body.truncate(limit);
                break;
            }
            anyhow::bail!("response too large");
        }
    }
    Ok(body)
}

fn client() -> anyhow::Result<&'static reqwest::Client> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }

    // reqwest is built without a bundled crypto provider (same setup as the updater).
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }

    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .connect_timeout(TIMEOUT)
        .user_agent(concat!(
            "Plico/",
            env!("CARGO_PKG_VERSION"),
            " (link preview)"
        ))
        .redirect(redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_REDIRECTS || !policy::is_url_allowed(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .dns_resolver(Arc::new(PublicResolver))
        // A proxy would resolve the host itself and bypass `PublicResolver`.
        .no_proxy()
        .build()?;

    Ok(CLIENT.get_or_init(|| client))
}

/// Resolves names with the system resolver and refuses the answer if any address is not public,
/// so a public-looking name cannot point a preview at the local network.
struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if addrs.is_empty() || addrs.iter().any(|addr| !policy::is_public_ip(addr.ip())) {
                return Err(format!("{host} resolves to a non-public address").into());
            }
            let addrs: Addrs = Box::new(addrs.into_iter());
            Ok(addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Real network access; run by hand: `cargo test --lib link_preview_network -- --ignored`.
    #[tokio::test]
    #[ignore]
    async fn link_preview_network_reads_a_public_page() {
        let fetched = fetch(&Url::parse("https://example.com/").unwrap())
            .await
            .unwrap();

        assert_eq!(fetched.metadata.title.as_deref(), Some("Example Domain"));
    }

    #[tokio::test]
    async fn local_addresses_are_refused_before_any_request() {
        for url in [
            "http://localhost/",
            "http://192.168.1.1/",
            "http://127.0.0.1/",
        ] {
            assert!(fetch(&Url::parse(url).unwrap()).await.is_err(), "{url}");
        }
    }
}
