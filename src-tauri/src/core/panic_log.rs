//! Writes panics to the app log.
//!
//! A release build started from Finder or at login has no terminal: the default hook prints a
//! panic to stderr, which goes nowhere. A panic on a background thread then only stops that
//! thread, and one on the main thread can leave the event loop unable to handle the tray menu,
//! with nothing in the log to tell why.

use std::any::Any;

/// Installs a panic hook that logs the panic (thread name, message, location) through `log`, then
/// runs the previous hook. Call once, after the log plugin is registered.
pub fn install() {
    let previous = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let location = info.location().map_or_else(
            || "unknown location".to_owned(),
            |at| format!("{}:{}", at.file(), at.line()),
        );
        log::error!(
            "panic on thread {name} at {location}: {}",
            loggable_message(info.payload())
        );

        previous(info);
    }));
}

/// The panic message as it may go to the log. A `&'static str` payload is a message with no
/// runtime arguments (`panic!("…")`, `Option::unwrap`, `unreachable!()`) and is kept. Any
/// formatted message is a `String` and is not: it can quote the data being handled, as the
/// standard library's own messages do (a slice out of a char boundary prints the string,
/// `Result::expect` adds the error), so only its length is logged. This includes
/// `Option::expect("…")`; the `file:line` logged with it still points at the failing call.
fn loggable_message(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        return (*message).to_owned();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return format!("formatted message withheld ({} bytes)", message.len());
    }

    "message of an unknown type".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_literals_and_withholds_formatted_messages() {
        let literal: Box<dyn Any + Send> = Box::new("cache poisoned");
        assert_eq!(loggable_message(literal.as_ref()), "cache poisoned");

        let formatted: Box<dyn Any + Send> = Box::new(String::from(
            "byte index 3 is not a char boundary of `secret é`",
        ));
        let logged = loggable_message(formatted.as_ref());
        assert!(!logged.contains("secret"), "{logged}");
        assert!(logged.contains("bytes"), "{logged}");

        let other: Box<dyn Any + Send> = Box::new(7_u8);
        assert_eq!(
            loggable_message(other.as_ref()),
            "message of an unknown type"
        );
    }

    #[test]
    fn a_slice_panic_does_not_reach_the_log_text() {
        let copied = String::from("token é");
        let payload = std::panic::catch_unwind(|| {
            let _ = &copied[..7];
        })
        .expect_err("slicing inside a char panics");
        assert!(!loggable_message(payload.as_ref()).contains("token"));
    }
}
