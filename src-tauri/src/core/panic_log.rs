//! Writes panics to the app log.
//!
//! A release build started from Finder or at login has no terminal: the default hook prints a
//! panic to stderr, which goes nowhere. A panic on a background thread then only stops that
//! thread, and one on the main thread can leave the event loop unable to handle the tray menu,
//! with nothing in the log to tell why.

/// Installs a panic hook that logs the panic (thread name, message, location) through `log`, then
/// runs the previous hook. Call once, after the log plugin is registered.
pub fn install() {
    let previous = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        log::error!("panic on thread {name}: {info}");

        previous(info);
    }));
}
