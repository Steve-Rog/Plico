//! Link → the same link without its tracking parameters. Only the query is touched, by name, and
//! everything else stays byte for byte; nothing is looked up on the network.

/// Every parameter that starts like this is campaign tracking (`utm_source`, `utm_medium`, …).
const TRACKING_PREFIX: &str = "utm_";

/// Click, campaign and mailing identifiers added to links by advertisers, newsletters and share
/// buttons, in lowercase. No page reads them to choose what it shows. Names a site may use for
/// itself (`ref`, `si`, `source`, `s`, …) and Marketo's `mkt_tok`, which its unsubscribe pages
/// read, are left out on purpose.
const TRACKING_PARAMS: &[&str] = &[
    "__hsfp",
    "__hssc",
    "__hstc",
    "_ga",
    "_gl",
    "_hsenc",
    "_hsmi",
    "_openstat",
    "dclid",
    "fbclid",
    "gad_campaignid",
    "gad_source",
    "gbraid",
    "gclid",
    "gclsrc",
    "hsctatracking",
    "igsh",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_id",
    "wbraid",
    "yclid",
    "ysclid",
];

/// A signed or one-time link can stop working when any of its parameters changes: a link with one
/// of these is left alone.
const SIGNATURE_PARAMS: &[&str] = &[
    "hdnea",
    "hdntl",
    "hdnts",
    "hmac",
    "mac",
    "q-signature",
    "sig",
    "sign",
    "signature",
    "token",
    "x-amz-signature",
    "x-goog-signature",
    "x-oss-signature",
    "x-signature",
];

/// `url` without its tracking parameters; `None` when it has none, or when it is signed.
pub fn without_tracking(url: &str) -> Option<String> {
    let url = url.trim();
    let (address, fragment) = url.split_at(url.find('#').unwrap_or(url.len()));
    let (page, query) = address.split_once('?')?;

    let params: Vec<&str> = query.split('&').collect();
    if params.iter().any(|param| is_named(param, SIGNATURE_PARAMS)) {
        return None;
    }
    let kept: Vec<&str> = params
        .iter()
        .copied()
        .filter(|param| !is_tracking(param))
        .collect();
    if kept.len() == params.len() {
        return None;
    }

    let separator = if kept.is_empty() { "" } else { "?" };
    Some(format!("{page}{separator}{}{fragment}", kept.join("&")))
}

/// Whether `param` (`name=value`) is in the tracking list or has the campaign prefix.
fn is_tracking(param: &str) -> bool {
    param_name(param).starts_with(TRACKING_PREFIX) || is_named(param, TRACKING_PARAMS)
}

fn is_named(param: &str, names: &[&str]) -> bool {
    names.contains(&param_name(param).as_str())
}

/// The name of `param` (`name=value`), in lowercase.
fn param_name(param: &str) -> String {
    param
        .split('=')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_tracking_parameters_only() {
        assert_eq!(
            without_tracking(
                "https://shop.example/p?id=7&utm_source=news&UTM_Medium=mail&size=M&fbclid=Iw#top"
            )
            .as_deref(),
            Some("https://shop.example/p?id=7&size=M#top")
        );
        assert_eq!(
            without_tracking("https://example.com/a/?gclid=1#s").as_deref(),
            Some("https://example.com/a/#s")
        );
        assert_eq!(
            without_tracking("www.example.com?utm_id=1").as_deref(),
            Some("www.example.com")
        );
    }

    #[test]
    fn keeps_every_other_byte() {
        assert_eq!(
            without_tracking("https://example.com/caffè?q=a+b%20c&&x&igsh=1&city=Forlì&e=😀")
                .as_deref(),
            Some("https://example.com/caffè?q=a+b%20c&&x&city=Forlì&e=😀")
        );
    }

    #[test]
    fn leaves_links_without_tracking() {
        for url in [
            "https://example.com",
            "https://example.com/?",
            "https://www.youtube.com/watch?v=abc&t=10&si=xyz",
            "https://example.com/?ref=home&source=menu&s=1&sid=2",
            "https://example.com/unsubscribe?mkt_tok=1",
            "https://example.com/?next=utm_source&autm_source=1",
            "https://example.com/#/page?utm_source=x",
            "https://example.com/utm_source=1",
            "",
        ] {
            assert_eq!(without_tracking(url), None, "{url}");
        }
    }

    #[test]
    fn leaves_signed_links() {
        for url in [
            "https://bucket.example/f?utm_source=a&X-Amz-Signature=ff",
            "https://example.com/login?token=abc&utm_medium=email",
        ] {
            assert_eq!(without_tracking(url), None, "{url}");
        }
    }

    #[test]
    fn lists_are_lowercase() {
        for name in TRACKING_PARAMS.iter().chain(SIGNATURE_PARAMS) {
            assert_eq!(*name, name.to_ascii_lowercase());
        }
    }
}
