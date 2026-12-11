//! The operating system's secure random generator, one backend per platform.
//!
//! Each backend fills the whole buffer or returns the OS error; callers never
//! see a partial fill.

use std::io;

/// Linux and Android: `getrandom(2)`, retried on `EINTR` and partial reads.
/// Kernels older than 3.17 answer `ENOSYS`; `/dev/urandom` serves those.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn fill(dest: &mut [u8]) -> io::Result<()> {
    let mut filled = 0;
    while filled < dest.len() {
        let rest = &mut dest[filled..];
        // SAFETY: `rest` is a live, writable buffer of `rest.len()` bytes for
        // the duration of the call; flags 0 asks for the urandom pool and
        // blocks only until it is initialised at boot.
        let read = unsafe { libc::getrandom(rest.as_mut_ptr().cast(), rest.len(), 0) };
        match usize::try_from(read) {
            Ok(read) => filled += read,
            Err(_) => {
                let error = io::Error::last_os_error();
                match error.raw_os_error() {
                    Some(libc::EINTR) => {}
                    Some(libc::ENOSYS) => return urandom(rest),
                    _ => return Err(error),
                }
            }
        }
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn urandom(dest: &mut [u8]) -> io::Result<()> {
    use std::io::Read as _;
    std::fs::File::open("/dev/urandom")?.read_exact(dest)
}

/// Apple platforms and the BSDs: `getentropy`, which never returns a partial
/// fill and takes at most 256 bytes per call.
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub(crate) fn fill(dest: &mut [u8]) -> io::Result<()> {
    for chunk in dest.chunks_mut(256) {
        // SAFETY: `chunk` is a live, writable buffer of `chunk.len()` (≤ 256)
        // bytes for the duration of the call.
        if unsafe { libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Windows: `BCryptGenRandom` with the system-preferred generator, at most
/// `u32::MAX` bytes per call.
#[cfg(windows)]
pub(crate) fn fill(dest: &mut [u8]) -> io::Result<()> {
    use windows_sys::Win32::Security::Cryptography::{
        BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
    };
    for chunk in dest.chunks_mut(usize::try_from(u32::MAX).unwrap_or(usize::MAX)) {
        let len = u32::try_from(chunk.len()).expect("chunks are at most u32::MAX bytes");
        // SAFETY: a null algorithm handle is valid with
        // BCRYPT_USE_SYSTEM_PREFERRED_RNG; `chunk` is a live, writable buffer
        // of `len` bytes for the duration of the call.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                chunk.as_mut_ptr(),
                len,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status < 0 {
            // NTSTATUS failures are negative; keep the code for diagnostics.
            return Err(io::Error::other(format!(
                "BCryptGenRandom failed with NTSTATUS {status:#010x}"
            )));
        }
    }
    Ok(())
}

/// The browser: `crypto.getRandomValues`, at most 65536 bytes per call. The
/// values land in a JS-owned array and are copied out, because the API refuses
/// views of shared wasm memory.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub(crate) fn fill(dest: &mut [u8]) -> io::Result<()> {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = crypto, js_name = getRandomValues, catch)]
        fn get_random_values(array: &js_sys::Uint8Array) -> Result<JsValue, JsValue>;
    }

    const CHUNK: usize = 65_536;
    let len = u32::try_from(dest.len().min(CHUNK)).expect("CHUNK fits in u32");
    let array = js_sys::Uint8Array::new_with_length(len);
    for chunk in dest.chunks_mut(CHUNK) {
        let view = if chunk.len() == CHUNK {
            array.clone()
        } else {
            array.subarray(0, u32::try_from(chunk.len()).expect("chunk ≤ CHUNK"))
        };
        get_random_values(&view).map_err(|error| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                format!("crypto.getRandomValues failed: {error:?}"),
            )
        })?;
        view.copy_to(chunk);
    }
    Ok(())
}

#[cfg(not(any(unix, windows, all(target_arch = "wasm32", target_os = "unknown"))))]
pub(crate) fn fill(_dest: &mut [u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "no operating-system random source on this target",
    ))
}
