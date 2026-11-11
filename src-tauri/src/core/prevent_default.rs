/// Sets up the prevent-default plugin, which turns off the webview's built-in browser behavior
/// (context menu, F5 reload, Ctrl+P print, Ctrl+F find, ...) so the app feels like a native
/// window.
///
/// Debug builds keep devtools / reload / context menu for development;
/// release builds turn everything off with `init()`.
pub fn init() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    #[cfg(debug_assertions)]
    {
        tauri_plugin_prevent_default::debug()
    }

    #[cfg(not(debug_assertions))]
    tauri_plugin_prevent_default::init()
}
