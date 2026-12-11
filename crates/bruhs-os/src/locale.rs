//! The user's preferred languages, most preferred first.
//!
//! Replaces `sys_locale::get_locales` from `sys-locale` 0.3 with the same
//! list:
//!
//! - macOS: `CFLocaleCopyPreferredLanguages`, as BCP 47 tags (`en-US`).
//! - Windows: `GetUserPreferredUILanguages` (`MUI_LANGUAGE_NAME`).
//! - Other Unix: `LANGUAGE` (colon separated), then `LC_ALL`,
//!   `LC_MESSAGES` and `LANG`, each cut at `.` or `@` with `_` turned into
//!   `-`, skipping empty variables and repeats.

/// The preferred language tags, most preferred first; empty when unknown.
pub fn preferred_languages() -> Vec<String> {
    sys::preferred()
}

/// The POSIX-locale rule: `LANGUAGE` entries, then `LC_ALL`, `LC_MESSAGES`
/// and `LANG`. `get` returns a variable's value (`None` when unset or not
/// UTF-8).
pub fn from_posix_env(get: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut add = |locale: &str| {
        let tag: String = locale
            .chars()
            .take_while(|&c| c != '.' && c != '@')
            .map(|c| if c == '_' { '-' } else { c })
            .collect();
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    };
    if let Some(language) = get("LANGUAGE").filter(|value| !value.is_empty()) {
        language.split(':').for_each(&mut add);
    }
    for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(value) = get(name).filter(|value| !value.is_empty()) {
            add(&value);
        }
    }
    tags
}

#[cfg(all(unix, not(target_os = "macos")))]
mod sys {
    pub fn preferred() -> Vec<String> {
        super::from_posix_env(|name| std::env::var(name).ok())
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use std::ffi::c_void;

    type CFIndex = isize;
    type CFTypeRef = *const c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> CFTypeRef;
        fn CFArrayGetCount(array: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(array: CFTypeRef, index: CFIndex) -> CFTypeRef;
        fn CFStringGetLength(string: CFTypeRef) -> CFIndex;
        fn CFStringGetBytes(
            string: CFTypeRef,
            range: CFRange,
            encoding: u32,
            loss_byte: u8,
            external: u8,
            buffer: *mut u8,
            max_len: CFIndex,
            used_len: *mut CFIndex,
        ) -> CFIndex;
        fn CFRelease(object: CFTypeRef);
    }

    /// The UTF-8 bytes of a CFString, `None` when it has none.
    ///
    /// # Safety
    /// `string` must be a valid CFString.
    unsafe fn utf8(string: CFTypeRef) -> Option<String> {
        if string.is_null() {
            return None;
        }
        // SAFETY: the caller passes a valid CFString (checked non-null above).
        let length = unsafe { CFStringGetLength(string) };
        let range = CFRange {
            location: 0,
            length,
        };
        let mut needed: CFIndex = 0;
        // SAFETY: a null buffer with length 0 only measures the output.
        unsafe {
            CFStringGetBytes(
                string,
                range,
                UTF8,
                0,
                0,
                std::ptr::null_mut(),
                0,
                &mut needed,
            );
        }
        let capacity = usize::try_from(needed).ok().filter(|n| *n > 0)?;
        let mut buffer = vec![0u8; capacity];
        let mut written: CFIndex = 0;
        // SAFETY: `buffer` holds `needed` writable bytes.
        unsafe {
            CFStringGetBytes(
                string,
                range,
                UTF8,
                0,
                0,
                buffer.as_mut_ptr(),
                needed,
                &mut written,
            );
        }
        buffer.truncate(usize::try_from(written).unwrap_or(0));
        String::from_utf8(buffer).ok()
    }

    /// Like sys-locale, the list ends at the first entry that cannot be read.
    pub fn preferred() -> Vec<String> {
        // SAFETY: no preconditions; the array is ours to release.
        let array = unsafe { CFLocaleCopyPreferredLanguages() };
        if array.is_null() {
            return Vec::new();
        }
        // SAFETY: `array` is a valid CFArray.
        let count = unsafe { CFArrayGetCount(array) };
        let mut tags = Vec::new();
        for index in 0..count {
            // SAFETY: `index` is in bounds; the elements are CFStrings that
            // the array keeps alive until it is released below.
            let tag = unsafe { utf8(CFArrayGetValueAtIndex(array, index)) };
            match tag {
                Some(tag) => tags.push(tag),
                None => break,
            }
        }
        // SAFETY: we own the copied array and no longer use it.
        unsafe { CFRelease(array) };
        tags
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    pub fn preferred() -> Vec<String> {
        let mut count = 0u32;
        let mut len = 0u32;
        // SAFETY: a null buffer asks for the required length in `len`.
        let sized = unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                std::ptr::null_mut(),
                &mut len,
            )
        };
        if sized == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; usize::try_from(len).unwrap_or(0)];
        // SAFETY: `buffer` holds `len` writable UTF-16 units.
        let filled = unsafe {
            GetUserPreferredUILanguages(
                MUI_LANGUAGE_NAME,
                &mut count,
                buffer.as_mut_ptr(),
                &mut len,
            )
        };
        if filled == 0 {
            return Vec::new();
        }
        buffer.truncate(usize::try_from(len).unwrap_or(0));
        // NUL-separated names ending with two NULs.
        buffer
            .split(|unit| *unit == 0)
            .filter(|part| !part.is_empty())
            .filter_map(|part| String::from_utf16(part).ok())
            .collect()
    }
}

#[cfg(not(any(unix, windows)))]
mod sys {
    pub fn preferred() -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_variables_in_order_without_repeats() {
        let env = |name: &str| {
            match name {
                "LANGUAGE" => Some("fr_CA:de::en_US.UTF-8"),
                "LC_ALL" => Some(""),
                "LC_MESSAGES" => Some("de"),
                "LANG" => Some("pt_BR.UTF-8@euro"),
                _ => None,
            }
            .map(str::to_owned)
        };
        assert_eq!(from_posix_env(env), ["fr-CA", "de", "", "en-US", "pt-BR"]);
        assert!(from_posix_env(|_| None).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_lists_at_least_one_language() {
        assert!(!preferred_languages().is_empty());
    }
}
