//! The `plico://update/…` links the Windows update notification opens. Windows starts the
//! registered handler (a second `Plico.exe` with the link as its argument) for a click on the
//! toast or on its button, also from the notification center, and the single-instance plugin
//! passes the arguments to the running Plico.
//!
//! Any page or program can open such a link, so a link only opens Preferences unless it carries
//! the token of the running process, which only the notification knows.
//!
//! The notification about stale "Run as administrator" tasks opens [`ADMIN_TASKS_URL`] the same
//! way: Preferences on that setting, nothing more.

/// The URL scheme, registered for the current user when the notification is shown.
pub const SCHEME: &str = "plico";
/// A click on the notification: Preferences, with the update card.
#[cfg(any(target_os = "windows", test))]
pub const OPEN_URL: &str = "plico://update/open";
/// A click on the stale administrator tasks notification: Preferences on "Run as administrator".
pub const ADMIN_TASKS_URL: &str = "plico://admin/tasks";
const PREFIX: &str = "plico://update/";
const INSTALL_PATH: &str = "install";
const TOKEN_PARAM: &str = "token=";

/// What a link asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Link {
    Open,
    /// Preferences on "Run as administrator", where the stale tasks can be removed.
    AdminTasks,
    /// Install the update found by the last check; `token` must match the running process.
    Install {
        token: String,
    },
}

/// The link among a second instance's arguments, if any.
pub fn find(args: &[String]) -> Option<Link> {
    args.iter().find_map(|arg| parse(arg))
}

/// Reads a `plico://update/…` link; anything else under the scheme is treated as `Open`, so an
/// unknown link still shows Plico instead of doing nothing. `None` for other arguments.
pub fn parse(arg: &str) -> Option<Link> {
    let bytes = arg.as_bytes();
    let is_ours = bytes.len() > SCHEME.len()
        && bytes[..SCHEME.len()].eq_ignore_ascii_case(SCHEME.as_bytes())
        && bytes[SCHEME.len()] == b':';
    if !is_ours {
        return None;
    }
    if arg
        .trim_end_matches('/')
        .eq_ignore_ascii_case(ADMIN_TASKS_URL)
    {
        return Some(Link::AdminTasks);
    }

    let Some(rest) = arg
        .get(..PREFIX.len())
        .filter(|head| head.eq_ignore_ascii_case(PREFIX))
        .map(|_| &arg[PREFIX.len()..])
    else {
        return Some(Link::Open);
    };
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    if !path
        .trim_end_matches('/')
        .eq_ignore_ascii_case(INSTALL_PATH)
    {
        return Some(Link::Open);
    }
    let token = query
        .split('&')
        .find_map(|pair| pair.strip_prefix(TOKEN_PARAM))
        .unwrap_or_default()
        .trim_end_matches('/');
    Some(Link::Install {
        token: token.to_owned(),
    })
}

/// The link of the notification's "Update and restart" button.
#[cfg(any(target_os = "windows", test))]
pub fn install_url(token: &str) -> String {
    format!("{PREFIX}{INSTALL_PATH}?{TOKEN_PARAM}{token}")
}

/// A token for this process, as hex: two outputs of the standard library's hasher, whose keys
/// come from the OS random generator, so the token cannot be guessed (no randomness crate).
pub fn new_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let mut token = String::with_capacity(32);
    for half in 0..2u8 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u8(half);
        token.push_str(&format!("{:016x}", hasher.finish()));
    }
    token
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_notification_links() {
        assert_eq!(parse(OPEN_URL), Some(Link::Open));
        assert_eq!(
            parse(&install_url("abc")),
            Some(Link::Install {
                token: "abc".to_owned()
            })
        );
        // Windows or a browser may add a trailing slash or change the case of the scheme.
        assert_eq!(
            parse("PLICO://update/install/?token=abc/"),
            Some(Link::Install {
                token: "abc".to_owned()
            })
        );
    }

    #[test]
    fn reads_the_admin_tasks_link() {
        assert_eq!(parse(ADMIN_TASKS_URL), Some(Link::AdminTasks));
        assert_eq!(parse("PLICO://admin/tasks/"), Some(Link::AdminTasks));
        assert_eq!(parse("plico://admin/tasks?x=1"), Some(Link::Open));
        assert_eq!(parse("plico://admin"), Some(Link::Open));
    }

    #[test]
    fn other_links_only_open() {
        assert_eq!(parse("plico://somewhere"), Some(Link::Open));
        assert_eq!(parse("plico:"), Some(Link::Open));
        assert_eq!(
            parse("plico://update/install"),
            Some(Link::Install {
                token: String::new()
            })
        );
    }

    #[test]
    fn ignores_other_arguments() {
        assert_eq!(parse("C:\\Program Files\\Plico\\Plico.exe"), None);
        assert_eq!(parse("--autostart"), None);
        assert_eq!(parse("plicox://update/open"), None);
        assert_eq!(parse("pli"), None);
        assert_eq!(parse("plicò://"), None);
        let args = ["Plico.exe".to_owned(), OPEN_URL.to_owned()];
        assert_eq!(find(&args), Some(Link::Open));
    }

    #[test]
    fn tokens_differ() {
        let token = new_token();
        assert_eq!(token.len(), 32);
        assert_ne!(token, new_token());
    }
}
