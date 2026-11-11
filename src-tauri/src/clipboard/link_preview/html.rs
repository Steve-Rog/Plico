//! Reads preview metadata from the start of an HTML page: title, description, site name, image and
//! icon. Only `<meta>`, `<link>` and `<title>` in the head are looked at, so a small tag scanner is
//! enough and no HTML parser dependency is needed. Text comes out as plain text.

use url::Url;

/// Metadata found in a page; URLs are absolute.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PageMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub site_name: Option<String>,
    pub image_url: Option<Url>,
    pub icon_url: Option<Url>,
}

const MAX_TEXT_CHARS: usize = 300;

/// Extracts metadata from `html`, resolving relative URLs against `page_url`.
pub fn extract(html: &str, page_url: &Url) -> PageMetadata {
    let mut og_title = None;
    let mut og_image = None;
    let mut twitter_image = None;
    let mut description = None;
    let mut og_description = None;
    let mut site_name = None;
    let mut title = None;
    let mut icon = None;
    let mut apple_icon = None;
    // Only the first `<title>` is read: a page full of unclosed ones would otherwise be scanned to
    // the end once per tag.
    let mut title_seen = false;

    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        let after = &rest[end + 1..];
        let (name, attrs) = split_tag(tag);

        match name.as_str() {
            "/head" | "body" => break,
            "title" if !title_seen => {
                title_seen = true;
                // ASCII match, so `close` is a char boundary; no lowercased copy of the page.
                let close = after
                    .as_bytes()
                    .windows(b"</title".len())
                    .position(|window| window.eq_ignore_ascii_case(b"</title"));
                if let Some(close) = close {
                    title = clean_text(&after[..close]);
                }
            }
            "meta" => {
                let key = attr(attrs, "property").or_else(|| attr(attrs, "name"));
                let content = attr(attrs, "content");
                if let (Some(key), Some(content)) = (key, content) {
                    match key.to_ascii_lowercase().as_str() {
                        "og:title" => og_title = og_title.or_else(|| clean_text(&content)),
                        "og:description" => {
                            og_description = og_description.or_else(|| clean_text(&content));
                        }
                        "description" => description = description.or_else(|| clean_text(&content)),
                        "og:site_name" => site_name = site_name.or_else(|| clean_text(&content)),
                        "og:image" | "og:image:url" | "og:image:secure_url" => {
                            og_image = og_image.or_else(|| resolve(page_url, &content));
                        }
                        "twitter:image" | "twitter:image:src" => {
                            twitter_image = twitter_image.or_else(|| resolve(page_url, &content));
                        }
                        _ => {}
                    }
                }
            }
            "link" => {
                let rel = attr(attrs, "rel").unwrap_or_default().to_ascii_lowercase();
                let href = attr(attrs, "href");
                if let Some(href) = href {
                    let rels: Vec<&str> = rel.split_ascii_whitespace().collect();
                    if rels.contains(&"icon") && icon.is_none() {
                        icon = resolve(page_url, &href);
                    } else if rels.contains(&"apple-touch-icon") && apple_icon.is_none() {
                        apple_icon = resolve(page_url, &href);
                    }
                }
            }
            _ => {}
        }

        rest = after;
    }

    PageMetadata {
        title: og_title.or(title),
        description: og_description.or(description),
        site_name,
        image_url: og_image.or(twitter_image),
        icon_url: apple_icon
            .or(icon)
            .or_else(|| page_url.join("/favicon.ico").ok()),
    }
}

/// Splits `meta property="og:title" content="x"` into a lowercase tag name and its attributes.
fn split_tag(tag: &str) -> (String, &str) {
    let tag = tag.trim_end_matches('/').trim();
    let name_end = tag
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(tag.len());
    (tag[..name_end].to_ascii_lowercase(), &tag[name_end..])
}

/// Value of attribute `name` (quoted with `"` or `'`, or unquoted), entities decoded.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let mut search_from = 0;

    while let Some(found) = lower[search_from..].find(name) {
        let start = search_from + found;
        search_from = start + name.len();

        let before_ok = start == 0 || lower.as_bytes()[start - 1].is_ascii_whitespace();
        let rest = attrs[start + name.len()..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }

        let value = rest[1..].trim_start();
        let raw = match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let inner = &value[1..];
                &inner[..inner.find(quote).unwrap_or(inner.len())]
            }
            Some(_) => {
                &value[..value
                    .find(|c: char| c.is_ascii_whitespace())
                    .unwrap_or(value.len())]
            }
            None => "",
        };
        return Some(decode_entities(raw));
    }

    None
}

fn resolve(page_url: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    if href.is_empty() || href.starts_with("data:") {
        return None;
    }
    page_url.join(href).ok()
}

/// Plain text: entities decoded, tags dropped, whitespace collapsed, capped in length.
fn clean_text(raw: &str) -> Option<String> {
    let mut text = String::new();
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }

    let decoded = decode_entities(&text);
    let collapsed = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    Some(collapsed.chars().take(MAX_TEXT_CHARS).collect())
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        // Entities are short; look for `;` within the next 12 characters (char-safe).
        let window_end = rest
            .char_indices()
            .nth(12)
            .map_or(rest.len(), |(index, _)| index);
        let Some(semi) = rest[..window_end].find(';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };

        let entity = &rest[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse().ok()))
                .and_then(char::from_u32),
        };

        match decoded {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Url {
        Url::parse("https://www.example.com/blog/post").unwrap()
    }

    #[test]
    fn open_graph_tags_win_over_plain_tags() {
        let html = r#"<!doctype html><html><head>
            <title>Plain &amp; simple</title>
            <meta name="description" content="Plain description">
            <meta property="og:title" content="Rich &quot;title&quot;">
            <meta property='og:description' content='Rich description'>
            <meta property="og:site_name" content="Example">
            <meta property="og:image" content="/img/cover.jpg">
            <link rel="icon" href="favicon-32.png">
            </head><body><meta property="og:title" content="ignored"></body></html>"#;

        let meta = extract(html, &page());

        assert_eq!(meta.title.as_deref(), Some("Rich \"title\""));
        assert_eq!(meta.description.as_deref(), Some("Rich description"));
        assert_eq!(meta.site_name.as_deref(), Some("Example"));
        assert_eq!(
            meta.image_url.unwrap().as_str(),
            "https://www.example.com/img/cover.jpg"
        );
        assert_eq!(
            meta.icon_url.unwrap().as_str(),
            "https://www.example.com/blog/favicon-32.png"
        );
    }

    #[test]
    fn falls_back_to_title_tag_twitter_image_and_favicon_ico() {
        let html = "<head><TITLE>  Only\n a   title </TITLE>\
                    <meta name=twitter:image content=https://cdn.example.com/a.png></head>";

        let meta = extract(html, &page());

        assert_eq!(meta.title.as_deref(), Some("Only a title"));
        assert_eq!(
            meta.image_url.unwrap().as_str(),
            "https://cdn.example.com/a.png"
        );
        assert_eq!(
            meta.icon_url.unwrap().as_str(),
            "https://www.example.com/favicon.ico"
        );
    }

    #[test]
    fn markup_inside_text_is_dropped_and_length_is_capped() {
        let long = "x".repeat(1000);
        let html = format!("<head><title><b>Bold</b> &#8211; {long}</title></head>");

        let title = extract(&html, &page()).title.unwrap();

        assert!(title.starts_with("Bold – xxx"));
        assert_eq!(title.chars().count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn ampersand_before_multibyte_text_does_not_panic() {
        let html = "<head><title>Caffè & tè — più già</title></head>";

        assert_eq!(
            extract(html, &page()).title.as_deref(),
            Some("Caffè & tè — più già")
        );
    }

    #[test]
    fn data_urls_and_empty_values_are_ignored() {
        let html = r#"<head><meta property="og:image" content="data:image/png;base64,AAA">
            <meta property="og:title" content="   "></head>"#;

        let meta = extract(html, &page());

        assert_eq!(meta.image_url, None);
        assert_eq!(meta.title, None);
    }
}
