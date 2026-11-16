//! Startup failures the user has to see: setup cannot go on, so Plico shows a native error
//! message and quits with code 1 once it is closed, instead of panicking without a word.

use tauri::AppHandle;

/// Shows `message` in a native error dialog titled "Plico" and exits with code 1 when the user
/// closes it. Setup must return right after calling this and set up nothing else.
pub fn report_and_exit(app: &AppHandle, message: String) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

    let exit_handle = app.clone();
    app.dialog()
        .message(message)
        .title("Plico")
        .kind(MessageDialogKind::Error)
        .show(move |_| exit_handle.exit(1));
}
