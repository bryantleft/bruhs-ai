//! The IANA name of the zone the OS is set to, as the OS itself reports it.
//!
//! Replaces `iana_time_zone::get_timezone` (iana-time-zone 0.1) with the
//! same answers:
//!
//! - macOS: `CFTimeZoneCopySystem`'s name, after `CFTimeZoneResetSystem` so
//!   a zone changed while the app runs is seen; empty or longer than 64
//!   bytes counts as unknown.
//! - Linux: the `/etc/localtime` symlink target after `/usr/share/zoneinfo/`
//!   or `/etc/zoneinfo/` (absolute or `../`), else `/etc/timezone`
//!   (trailing whitespace removed), else OpenWrt's `/etc/config/system`
//!   (`option zonename`, else `option timezone`).
//! - Windows: ICU's default zone (`ucal_getDefaultTimeZone` from the
//!   system `icu.dll`, Windows 10 1903 and later), which maps the Windows
//!   zone and region to an IANA name with CLDR's table. iana-time-zone asks
//!   `Windows.Globalization.Calendar`, a WinRT API that windows-sys does not
//!   cover; it is built on the same ICU data. `icu.dll` is loaded at run
//!   time, so a Windows without it answers `None` instead of failing to
//!   start.
//! - Elsewhere: `None`.

/// The OS zone's IANA name, `None` when the OS does not say.
pub fn local_zone_name() -> Option<String> {
    sys::name()
}

#[cfg(target_vendor = "apple")]
mod sys {
    use std::ffi::{c_char, c_void, CStr};

    type CFTypeRef = *const c_void;
    type CFIndex = isize;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }
    const UTF8: u32 = 0x0800_0100;
    const MAX_LEN: usize = 64;

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFTimeZoneResetSystem();
        fn CFTimeZoneCopySystem() -> CFTypeRef;
        fn CFTimeZoneGetName(zone: CFTypeRef) -> CFTypeRef;
        fn CFStringGetCStringPtr(string: CFTypeRef, encoding: u32) -> *const c_char;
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

    /// The UTF-8 text of a CFString of at most `MAX_LEN` bytes.
    ///
    /// # Safety
    /// `string` must be a valid CFString.
    unsafe fn text(string: CFTypeRef) -> Option<String> {
        // SAFETY: `string` is a valid CFString (caller's contract).
        let direct = unsafe { CFStringGetCStringPtr(string, UTF8) };
        if !direct.is_null() {
            // SAFETY: a non-null result is a NUL-terminated UTF-8 C string
            // owned by `string`, which outlives this borrow.
            if let Ok(text) = unsafe { CStr::from_ptr(direct) }.to_str() {
                return Some(text.to_owned());
            }
        }
        // SAFETY: as above.
        let length = unsafe { CFStringGetLength(string) };
        let mut buffer = [0u8; MAX_LEN];
        let mut used: CFIndex = 0;
        // SAFETY: the range covers the whole string and `buffer` has
        // `MAX_LEN` writable bytes, which is the limit passed.
        let converted = unsafe {
            CFStringGetBytes(
                string,
                CFRange {
                    location: 0,
                    length,
                },
                UTF8,
                0,
                0,
                buffer.as_mut_ptr(),
                CFIndex::try_from(MAX_LEN).ok()?,
                &mut used,
            )
        };
        if converted != length {
            return None;
        }
        let bytes = buffer.get(..usize::try_from(used).ok()?)?;
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    pub fn name() -> Option<String> {
        // SAFETY: both calls have no preconditions; the reset only clears
        // CoreFoundation's cached system zone. We own the copied zone.
        let zone = unsafe {
            CFTimeZoneResetSystem();
            CFTimeZoneCopySystem()
        };
        if zone.is_null() {
            return None;
        }
        // SAFETY: `zone` is a valid CFTimeZone; the name it returns is
        // owned by it ("Get" rule) and is read before `zone` is released.
        let name = unsafe {
            let string = CFTimeZoneGetName(zone);
            let name = if string.is_null() { None } else { text(string) };
            CFRelease(zone);
            name
        };
        name.filter(|name| !name.is_empty() && name.len() <= MAX_LEN)
    }
}

#[cfg(target_os = "linux")]
mod sys {
    pub fn name() -> Option<String> {
        localtime_link()
            .or_else(etc_timezone)
            .or_else(|| super::openwrt(&std::fs::read("/etc/config/system").ok()?))
    }

    fn localtime_link() -> Option<String> {
        let target = std::fs::read_link("/etc/localtime")
            .ok()?
            .into_os_string()
            .into_string()
            .ok()?;
        super::zone_from_link(&target).map(str::to_owned)
    }

    fn etc_timezone() -> Option<String> {
        let contents = std::fs::read_to_string("/etc/timezone").ok()?;
        Some(contents.trim_end().to_owned())
    }
}

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    /// `int32_t ucal_getDefaultTimeZone(UChar*, int32_t, UErrorCode*)`.
    type DefaultZone = unsafe extern "C" fn(*mut u16, i32, *mut i32) -> i32;

    /// The system ICU's default zone. Windows 10 1903+ ships ICU as
    /// `icu.dll`; 1703–1809 (incl. Server 2019) ship the i18n half as
    /// `icuin.dll`. A name the embedded database cannot resolve (ICU's
    /// `Etc/Unknown`, or a raw Windows zone id) counts as no answer, so
    /// callers fall back instead of storing a zone they would later reject.
    pub fn name() -> Option<String> {
        ["icu.dll", "icuin.dll"]
            .into_iter()
            .find_map(default_zone_from)
            .filter(|name| crate::Zone::named(name).is_some())
    }

    fn default_zone_from(library: &str) -> Option<String> {
        let library: Vec<u16> = library.encode_utf16().chain([0]).collect();
        // SAFETY: `library` is NUL-terminated UTF-16; searching System32 only
        // keeps a planted DLL elsewhere from loading.
        let module = unsafe {
            LoadLibraryExW(
                library.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return None;
        }
        // SAFETY: `module` is a loaded module and the name is NUL-terminated.
        let name = unsafe { GetProcAddress(module, c"ucal_getDefaultTimeZone".as_ptr().cast()) }
            .and_then(|symbol| {
                // SAFETY: both ICU builds export `ucal_getDefaultTimeZone`
                // with the C signature `DefaultZone` spells out.
                let default_zone: DefaultZone = unsafe { std::mem::transmute(symbol) };
                let mut buffer = [0u16; 128];
                let mut status = 0i32;
                // SAFETY: `buffer` has the capacity passed and `status` is a
                // valid out pointer; ICU writes at most that many units.
                let len = unsafe {
                    default_zone(
                        buffer.as_mut_ptr(),
                        i32::try_from(buffer.len()).ok()?,
                        &mut status,
                    )
                };
                // U_ZERO_ERROR is 0, warnings are negative, failures positive.
                let len = usize::try_from(len).ok().filter(|_| status <= 0)?;
                String::from_utf16(buffer.get(..len)?).ok()
            });
        // SAFETY: `module` came from LoadLibraryExW and is no longer used.
        unsafe { FreeLibrary(module) };
        name.filter(|name| !name.is_empty())
    }
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux", windows)))]
mod sys {
    pub fn name() -> Option<String> {
        None
    }
}

/// The zone name in an `/etc/localtime` symlink target, after one of the
/// zoneinfo prefixes systemd accepts (and NixOS's `/etc/zoneinfo/`).
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux reads /etc/localtime for the name")
)]
fn zone_from_link(target: &str) -> Option<&str> {
    [
        "/usr/share/zoneinfo/",
        "../usr/share/zoneinfo/",
        "/etc/zoneinfo/",
        "../etc/zoneinfo/",
    ]
    .iter()
    .find_map(|prefix| target.strip_prefix(prefix))
}

/// OpenWrt's `/etc/config/system`: the `config system` section's
/// `option zonename` (IANA), else its last `option timezone` (POSIX).
///
/// Words are read lazily, as iana-time-zone does, so a broken quote or a
/// non-UTF-8 line fails the lookup only when the parser reaches it.
#[cfg_attr(
    not(any(target_os = "linux", test)),
    expect(dead_code, reason = "only Linux reads the OpenWrt config")
)]
fn openwrt(config: &[u8]) -> Option<String> {
    let mut in_system = false;
    let mut timezone = None;
    for line in config.split_inclusive(|b| *b == b'\n') {
        let mut words = Words(std::str::from_utf8(line).ok()?);
        let mut next = || words.next().transpose().ok();
        match next()? {
            Some("config") => in_system = next()? == Some("system") && next()?.is_none(),
            Some("option") if in_system => match next()? {
                Some("zonename") => {
                    if let (Some(name), None) = (next()?, next()?) {
                        return Some(name.to_owned());
                    }
                }
                Some("timezone") => {
                    if let (Some(value), None) = (next()?, next()?) {
                        timezone = Some(value.to_owned());
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    timezone
}

/// A config line's words: whitespace separated or `'…'`/`"…"` quoted (a
/// quoted word ends at its closing quote), up to a `#` comment. A word
/// with no closing quote is `Err(())` and ends the line.
struct Words<'a>(&'a str);

impl<'a> Iterator for Words<'a> {
    type Item = Result<&'a str, ()>;

    fn next(&mut self) -> Option<Self::Item> {
        let rest = self.0.trim_start();
        self.0 = "";
        if rest.is_empty() || rest.starts_with('#') {
            return None;
        }
        let (word, tail) = match rest.as_bytes()[0] {
            quote @ (b'\'' | b'"') => match rest[1..].split_once(char::from(quote)) {
                Some(split) => split,
                None => return Some(Err(())),
            },
            _ => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        self.0 = tail;
        Some(Ok(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localtime_links() {
        assert_eq!(
            zone_from_link("/usr/share/zoneinfo/Europe/Berlin"),
            Some("Europe/Berlin")
        );
        assert_eq!(
            zone_from_link("../usr/share/zoneinfo/Etc/UTC"),
            Some("Etc/UTC")
        );
        assert_eq!(
            zone_from_link("/etc/zoneinfo/Asia/Tokyo"),
            Some("Asia/Tokyo")
        );
        assert_eq!(zone_from_link("../etc/zoneinfo/UTC"), Some("UTC"));
        assert_eq!(zone_from_link("/var/db/timezone/zoneinfo/UTC"), None);
    }

    #[test]
    fn openwrt_config() {
        let config = "config system\n\toption hostname 'x'\n\toption timezone 'CST-8'\n\toption zonename 'Asia/Shanghai'\n";
        assert_eq!(openwrt(config.as_bytes()).as_deref(), Some("Asia/Shanghai"));
        let only_posix = "config system\n  option timezone \"CST-8\" # comment\n";
        assert_eq!(openwrt(only_posix.as_bytes()).as_deref(), Some("CST-8"));
        let other_section = "config other\n option zonename 'Europe/Paris'\n";
        assert_eq!(openwrt(other_section.as_bytes()), None);
        let extra_word = "config system\n option zonename 'A' 'B'\n";
        assert_eq!(openwrt(extra_word.as_bytes()), None);
        assert_eq!(openwrt(b"config system\n option zonename 'Asia\n"), None);
        // Words past the ones the parser needs are never read.
        let unread = b"config x 'broken\nconfig system\n option zonename Etc/UTC\n\xff";
        assert_eq!(openwrt(unread).as_deref(), Some("Etc/UTC"));
    }

    #[test]
    fn words_split_like_the_config_parser() {
        let all = |line| Words(line).collect::<Vec<_>>();
        assert_eq!(
            all("  option timezone 'CST-8'\n"),
            [Ok("option"), Ok("timezone"), Ok("CST-8")]
        );
        assert_eq!(all(r#""time 'Zone'""#), [Ok("time 'Zone'")]);
        assert_eq!(all("# all comment"), []);
        assert_eq!(all("a 'open"), [Ok("a"), Err(())]);
    }

    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    #[test]
    fn the_os_names_a_known_zone() {
        if let Some(name) = local_zone_name() {
            assert!(crate::Zone::named(&name).is_some(), "{name}");
        }
    }
}
