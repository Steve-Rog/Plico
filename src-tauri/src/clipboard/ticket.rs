//! Web address of a copied ticket (`SK-2342`), from the Jira / Linear address in the settings.

use url::Url;

/// Where the ticket's code goes in an address written as a template.
const PLACEHOLDER: &str = "{ticket}";

/// The page of `ticket` at `address`, or `None` when either is not usable. The address can be the
/// Jira site, the Linear workspace, a template with `{ticket}`, or the page of any other ticket;
/// only web pages are ever returned.
pub(crate) fn ticket_url(address: &str, ticket: &str) -> Option<String> {
    let address = address.trim();
    if address.is_empty() || !is_ticket(ticket) {
        return None;
    }

    let address = if address.contains("://") {
        address.to_owned()
    } else {
        format!("https://{address}")
    };
    let is_template = address.contains(PLACEHOLDER);
    let mut url = Url::parse(&address.replace(PLACEHOLDER, ticket)).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if is_template {
        return Some(url.into());
    }

    let host = url.host_str()?.to_owned();
    let mut path: Vec<String> = url
        .path_segments()?
        .filter(|segment| !segment.is_empty())
        .map(str::to_owned)
        .collect();

    if host == "linear.app" {
        path.truncate(1);
        if path.is_empty() {
            return None;
        }
        path.push("issue".into());
    } else if path.is_empty() || host.ends_with(".atlassian.net") {
        path = vec!["browse".into()];
    } else if path.last().is_some_and(|last| is_ticket(last)) {
        path.pop();
    }
    path.push(ticket.to_owned());

    url.set_path(&path.join("/"));
    url.set_query(None);
    url.set_fragment(None);

    Some(url.into())
}

/// `SK-2342`: a project key in capitals and a number, as the frontend's `ticket.ts` reads them.
fn is_ticket(value: &str) -> bool {
    let Some((project, number)) = value.split_once('-') else {
        return false;
    };

    (2..=10).contains(&project.len())
        && project.starts_with(|first: char| first.is_ascii_uppercase())
        && project
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
        && (1..=6).contains(&number.len())
        && number.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_page_of_a_ticket() {
        for (address, expected) in [
            (
                "https://acme.atlassian.net",
                "https://acme.atlassian.net/browse/SK-2342",
            ),
            (
                "acme.atlassian.net/jira/software/projects/SK/boards/1?view=x",
                "https://acme.atlassian.net/browse/SK-2342",
            ),
            (
                "https://linear.app/acme/",
                "https://linear.app/acme/issue/SK-2342",
            ),
            (
                "https://linear.app/acme/issue/SK-1/a-title",
                "https://linear.app/acme/issue/SK-2342",
            ),
            (
                "http://jira.acme.example:8080",
                "http://jira.acme.example:8080/browse/SK-2342",
            ),
            (
                "https://acme.example/jira/browse/SK-1",
                "https://acme.example/jira/browse/SK-2342",
            ),
            (
                "https://acme.example/find?id={ticket}&tab=1",
                "https://acme.example/find?id=SK-2342&tab=1",
            ),
        ] {
            assert_eq!(
                ticket_url(address, "SK-2342").as_deref(),
                Some(expected),
                "{address}"
            );
        }
    }

    #[test]
    fn refuses_what_is_not_a_web_page_or_a_ticket() {
        for address in [
            "",
            "   ",
            "file:///tmp/{ticket}",
            "https://linear.app",
            "https://",
        ] {
            assert_eq!(ticket_url(address, "SK-2342"), None, "{address}");
        }
        for ticket in [
            "",
            "SK",
            "sk-1",
            "S-1",
            "SK-",
            "SK-1/../x",
            "SK-1234567",
            "1K-2",
        ] {
            assert_eq!(
                ticket_url("https://acme.example/{ticket}", ticket),
                None,
                "{ticket}"
            );
        }
    }
}
