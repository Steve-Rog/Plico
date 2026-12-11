//! The "update available" system notification, with an "Update and restart" button; a click on
//! the notification itself opens Preferences, where the update card is.
//!
//! - **Windows**: the toast is built here with protocol activation (`plico://update/…`, see
//!   [`super::link`]), since a toast of an unpackaged app reports clicks in process only while it
//!   is on screen: from the notification center Windows needs something it can launch.
//! - **macOS**: the notification plugin's actions, reported in process while Plico runs (always,
//!   it lives in the menu bar).

use tauri::AppHandle;

/// The text of the notification, in the user's language.
pub struct AvailableText<'a> {
    pub title: &'a str,
    /// Mentions the button.
    pub body: &'a str,
    /// For a notification without the button.
    pub plain_body: &'a str,
    pub button: &'a str,
}

/// Registers what a click on the notification does. Call once in setup.
pub fn init(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::init(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Shows the notification; falls back to a plain one (no button) when it cannot be shown.
pub fn show_available(app: &AppHandle, text: &AvailableText<'_>) {
    #[cfg(target_os = "windows")]
    win::show(app, text);
    #[cfg(target_os = "macos")]
    macos::show(app, text);
}

/// Shows the notification about stale administrator tasks: a click opens Preferences on "Run as
/// administrator" ([`super::link::ADMIN_TASKS_URL`]); a plain one when the toast cannot be shown.
#[cfg(target_os = "windows")]
pub fn show_admin_tasks(app: &AppHandle, title: &str, body: &str) {
    let xml = link_toast_xml(title, body, super::link::ADMIN_TASKS_URL);
    win::show_xml(app, xml, title, body);
}

/// The XML of a toast without buttons whose click opens `open_url`. Every value is escaped.
#[cfg(any(target_os = "windows", test))]
fn link_toast_xml(title: &str, body: &str, open_url: &str) -> String {
    format!(
        concat!(
            r#"<toast activationType="protocol" launch="{open}">"#,
            r#"<visual><binding template="ToastGeneric">"#,
            "<text>{title}</text><text>{body}</text>",
            "</binding></visual>",
            "</toast>",
        ),
        open = escape_xml(open_url),
        title = escape_xml(title),
        body = escape_xml(body),
    )
}

/// The toast XML: a click on the toast opens `open_url`, the button `install_url`. Every value
/// is escaped, the version in the title comes from the release feed.
#[cfg(any(target_os = "windows", test))]
fn toast_xml(text: &AvailableText<'_>, open_url: &str, install_url: &str) -> String {
    format!(
        concat!(
            r#"<toast activationType="protocol" launch="{open}">"#,
            r#"<visual><binding template="ToastGeneric">"#,
            "<text>{title}</text><text>{body}</text>",
            "</binding></visual>",
            r#"<actions><action content="{button}" activationType="protocol" arguments="{install}"/></actions>"#,
            "</toast>",
        ),
        open = escape_xml(open_url),
        title = escape_xml(text.title),
        body = escape_xml(text.body),
        button = escape_xml(text.button),
        install = escape_xml(install_url),
    )
}

#[cfg(any(target_os = "windows", test))]
fn escape_xml(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(target_os = "windows")]
mod win {
    use tauri::AppHandle;
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    use super::super::link;
    use super::AvailableText;

    /// What toasts of a build run from `target\` show under, like the notification plugin: the
    /// identifier is only registered (on the Start menu shortcut) by the installer.
    const POWERSHELL_APP_ID: &str =
        "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe";
    const SCHEME_KEY: &str = r"Software\Classes\plico";

    /// Registers the links and shows the toast on a blocking thread (registry and WinRT calls).
    /// Plico running as administrator gets the plain notification: the `Plico.exe` Windows starts
    /// for a link has no administrator rights and cannot reach it.
    pub fn show(app: &AppHandle, text: &AvailableText<'_>) {
        if crate::admin::is_running_as_admin() {
            super::super::notify(app, text.title, text.plain_body);
            return;
        }

        let token = super::super::link_token(app);
        let xml = super::toast_xml(text, link::OPEN_URL, &link::install_url(&token));
        show_xml(app, xml, text.title, text.plain_body);
    }

    /// Registers the links and shows the toast `xml` on a blocking thread (registry and WinRT
    /// calls); a plain notification with `fallback_title` and `fallback_body` if that fails.
    pub fn show_xml(app: &AppHandle, xml: String, fallback_title: &str, fallback_body: &str) {
        let app_id = app_id(app);
        let fallback = (fallback_title.to_owned(), fallback_body.to_owned());
        let app = app.clone();

        tauri::async_runtime::spawn_blocking(move || {
            let shown = register_scheme()
                .and_then(|()| show_toast(&app_id, &xml).map_err(anyhow::Error::from));
            let Err(err) = shown else {
                return;
            };
            log::warn!("show toast failed, showing a plain notification: {err:#}");
            super::super::notify(&app, &fallback.0, &fallback.1);
        });
    }

    /// Shows the toast XML under `app_id`.
    fn show_toast(app_id: &str, xml: &str) -> windows::core::Result<()> {
        let document = XmlDocument::new()?;
        document.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&document)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id))?.Show(&toast)
    }

    /// The installed app's identifier, the one on its Start menu shortcut.
    fn app_id(app: &AppHandle) -> String {
        let from_build_folder = std::env::current_exe().is_ok_and(|exe| {
            exe.parent().is_some_and(|dir| {
                dir.ends_with(r"target\debug") || dir.ends_with(r"target\release")
            })
        });
        if from_build_folder {
            POWERSHELL_APP_ID.to_owned()
        } else {
            app.config().identifier.clone()
        }
    }

    /// Points `plico://` at this executable for the current user (no administrator rights), so
    /// Windows can start it for a click on the toast. Written each time: the path changes when
    /// Plico is reinstalled elsewhere.
    fn register_scheme() -> anyhow::Result<()> {
        use windows_registry::CURRENT_USER;

        let exe = std::env::current_exe()?;
        let command = format!("\"{}\" \"%1\"", exe.display());
        let key = CURRENT_USER.create(SCHEME_KEY)?;
        key.set_string("", "URL:Plico")?;
        key.set_string("URL Protocol", "")?;
        CURRENT_USER
            .create(format!(r"{SCHEME_KEY}\shell\open\command"))?
            .set_string("", command)?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use tauri::AppHandle;
    use tauri_plugin_notification::{Action, ActionPerformed, ActionType, NotificationExt};

    use super::AvailableText;

    const ACTION_TYPE: &str = "plico-update";
    const INSTALL_ACTION: &str = "install";
    /// What the plugin reports for a click on the notification itself.
    const TAP: &str = "tap";

    pub fn init(app: &AppHandle) {
        let handler_app = app.clone();
        let registered = app
            .notification()
            .on_action(move |performed| on_action(&handler_app, performed));
        if let Err(err) = registered {
            log::warn!("update notification: register the click handler failed: {err}");
        }
    }

    /// Runs on the plugin's thread. Only the update notification has a button, so any action
    /// other than a tap is "Update and restart" (macOS reports a button by its title).
    fn on_action(app: &AppHandle, performed: &ActionPerformed) {
        if performed.action_id() != TAP {
            super::super::install_from_notification(app);
            return;
        }
        let ours = performed
            .notification()
            .and_then(|notification| notification.action_type_id())
            == Some(ACTION_TYPE);
        if ours {
            super::super::open_preferences(app);
        }
    }

    /// Shows the notification with the button; a plain one if it cannot be prepared.
    pub fn show(app: &AppHandle, text: &AvailableText<'_>) {
        let notification = app.notification();
        // Registered again each time: the button follows the current language.
        let action_type = ActionType::builder(ACTION_TYPE)
            .actions(vec![Action::builder(INSTALL_ACTION, text.button).build()])
            .build();
        if let Err(err) = notification.register_action_types(vec![action_type]) {
            log::warn!("update notification: register the button failed: {err}");
        }
        let shown = notification
            .builder()
            .title(text.title)
            .body(text.body)
            .action_type_id(ACTION_TYPE)
            .show();
        if let Err(err) = shown {
            log::warn!("show update notification failed, showing a plain one: {err}");
            super::super::notify(app, text.title, text.plain_body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_xml_escapes_every_value() {
        let text = AvailableText {
            title: "Plico 1.3.0 <beta> & \"more\"",
            body: "Body",
            plain_body: "Plain",
            button: "Update & restart",
        };
        let xml = toast_xml(
            &text,
            "plico://update/open",
            "plico://update/install?token=a&b",
        );

        assert!(xml.contains("<text>Plico 1.3.0 &lt;beta&gt; &amp; &quot;more&quot;</text>"));
        assert!(xml.contains(r#"content="Update &amp; restart""#));
        assert!(xml.contains(r#"arguments="plico://update/install?token=a&amp;b""#));
        assert!(xml.contains(r#"launch="plico://update/open""#));
        assert!(xml.starts_with(r#"<toast activationType="protocol""#));
    }

    #[test]
    fn link_toast_xml_has_no_button() {
        let xml = link_toast_xml("A & B", "<body>", "plico://admin/tasks");

        assert!(xml.contains(r#"launch="plico://admin/tasks""#));
        assert!(xml.contains("<text>A &amp; B</text><text>&lt;body&gt;</text>"));
        assert!(!xml.contains("<actions>"));
    }
}
