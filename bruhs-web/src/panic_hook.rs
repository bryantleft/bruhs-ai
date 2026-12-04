//! Reports Rust panics to the browser console.
//!
//! Without a hook, a panic in the WASM bundle surfaces only as an opaque
//! `RuntimeError: unreachable`. This writes the panic message and the
//! JavaScript stack to `console.error` instead. It replaces the archived
//! `console_error_panic_hook` crate and behaves the same way.

use std::panic::{self, PanicHookInfo};
use std::sync::Once;

/// Installs the hook. Calls after the first do nothing.
pub fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| panic::set_hook(Box::new(report)));
}

#[cfg(target_arch = "wasm32")]
fn report(info: &PanicHookInfo<'_>) {
    console::error(&message(&info.to_string(), &console::stack()));
}

/// Native builds (tests) have no console or JavaScript stack: print the panic.
#[cfg(not(target_arch = "wasm32"))]
fn report(info: &PanicHookInfo<'_>) {
    use std::io::Write;
    // Nothing useful can be done if stderr is closed.
    let _ = writeln!(std::io::stderr(), "{info}");
}

/// The text logged for a panic: the panic itself, then the stack.
///
/// The stack goes into the message body because Firefox's console rewrites
/// the stack it attaches to a logged message and mangles Rust symbols in the
/// process. The trailing blank lines stop Safari's console from collapsing
/// the message.
#[cfg_attr(
    all(not(target_arch = "wasm32"), not(test)),
    expect(dead_code, reason = "only the wasm hook formats a console message")
)]
fn message(panic: &str, stack: &str) -> String {
    format!("{panic}\n\nStack:\n\n{stack}\n\n")
}

#[cfg(target_arch = "wasm32")]
mod console {
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen]
    extern "C" {
        type Error;

        #[wasm_bindgen(constructor)]
        fn new() -> Error;

        #[wasm_bindgen(structural, method, getter)]
        fn stack(error: &Error) -> String;

        #[wasm_bindgen(js_namespace = console)]
        pub(super) fn error(message: &str);
    }

    /// The JavaScript stack at the point of the panic.
    pub(super) fn stack() -> String {
        Error::new().stack()
    }
}

#[cfg(test)]
mod tests {
    use super::message;

    #[test]
    fn message_puts_the_stack_after_the_panic() {
        assert_eq!(
            message("panicked at src/a.rs:1:1:\nboom", "at f (app.wasm:1)"),
            "panicked at src/a.rs:1:1:\nboom\n\nStack:\n\nat f (app.wasm:1)\n\n"
        );
    }
}
