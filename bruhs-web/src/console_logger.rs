//! Sends `log` records to the browser console.
//!
//! Each record's message (just the formatted arguments, no level or target
//! prefix) goes to the console method for its level: `console.error` for
//! errors, `warn`, `info`, `log` for debug and `debug` for trace. Records
//! above `log::max_level()` are dropped. It replaces the `console_log` 1.x
//! crate (without its `color` feature) and behaves the same way.

use log::{Level, Log, Metadata, Record, SetLoggerError};

/// Installs the logger at `level`. Fails if a logger is already installed.
pub fn init_with_level(level: Level) -> Result<(), SetLoggerError> {
    log::set_logger(&ConsoleLogger)?;
    log::set_max_level(level.to_level_filter());
    Ok(())
}

struct ConsoleLogger;

impl Log for ConsoleLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            write(method(record.level()), &record.args().to_string());
        }
    }

    fn flush(&self) {}
}

/// The console method a level is written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Error,
    Warn,
    Info,
    Log,
    Debug,
}

fn method(level: Level) -> Method {
    match level {
        Level::Error => Method::Error,
        Level::Warn => Method::Warn,
        Level::Info => Method::Info,
        Level::Debug => Method::Log,
        Level::Trace => Method::Debug,
    }
}

#[cfg(target_arch = "wasm32")]
fn write(method: Method, message: &str) {
    match method {
        Method::Error => console::error(message),
        Method::Warn => console::warn(message),
        Method::Info => console::info(message),
        Method::Log => console::log(message),
        Method::Debug => console::debug(message),
    }
}

/// Native builds (tests) have no console: print to stderr instead.
#[cfg(not(target_arch = "wasm32"))]
fn write(method: Method, message: &str) {
    use std::io::Write;
    // Nothing useful can be done if stderr is closed.
    let _ = writeln!(std::io::stderr(), "[{method:?}] {message}");
}

#[cfg(target_arch = "wasm32")]
mod console {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn error(message: &str);
        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn warn(message: &str);
        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn info(message: &str);
        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn log(message: &str);
        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn debug(message: &str);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    #[test]
    fn levels_map_to_console_methods() {
        assert_eq!(method(Level::Error), Method::Error);
        assert_eq!(method(Level::Warn), Method::Warn);
        assert_eq!(method(Level::Info), Method::Info);
        assert_eq!(method(Level::Debug), Method::Log);
        assert_eq!(method(Level::Trace), Method::Debug);
    }

    #[test]
    fn records_above_the_max_level_are_disabled() {
        let logger = ConsoleLogger;
        let previous = log::max_level();
        log::set_max_level(LevelFilter::Info);
        let at = |level| Metadata::builder().level(level).build();
        assert!(logger.enabled(&at(Level::Error)));
        assert!(logger.enabled(&at(Level::Info)));
        assert!(!logger.enabled(&at(Level::Debug)));
        log::set_max_level(previous);
    }
}
