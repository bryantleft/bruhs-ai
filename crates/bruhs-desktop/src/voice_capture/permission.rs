use block2::RcBlock;
use objc2::{class, msg_send, runtime::Bool};
use objc2_foundation::NSString;

#[link(name = "AVFoundation", kind = "framework")]
extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}

// AVAuthorizationStatus is an NSInteger in AVCaptureDevice.h.
const NOT_DETERMINED: isize = 0;
const RESTRICTED: isize = 1;
const DENIED: isize = 2;
const AUTHORIZED: isize = 3;

pub(crate) const MICROPHONE_SETTINGS_URL: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";

#[derive(Debug, thiserror::Error)]
pub(crate) enum AccessError {
    #[error("Allow Bruhs in System Settings → Privacy & Security → Microphone, then try again.")]
    Denied,
    #[error("Microphone access is restricted on this Mac.")]
    Restricted,
    #[error("Couldn't check microphone access. Try again.")]
    Unavailable,
}

pub(crate) async fn request() -> Result<(), AccessError> {
    let device = class!(AVCaptureDevice);
    // SAFETY: AVMediaTypeAudio is a system-owned NSString and the method
    // returns the documented NSInteger status for that media type.
    let status: isize =
        unsafe { msg_send![device, authorizationStatusForMediaType: AVMediaTypeAudio] };
    match status {
        AUTHORIZED => return Ok(()),
        DENIED => return Err(AccessError::Denied),
        RESTRICTED => return Err(AccessError::Restricted),
        NOT_DETERMINED => {}
        _ => return Err(AccessError::Unavailable),
    }

    let (answer, permission) = async_channel::bounded(1);
    let completion = RcBlock::new(move |granted: Bool| {
        let _ = answer.try_send(granted.as_bool());
    });
    // SAFETY: AVFoundation copies the completion block. It may call it on
    // any thread, and the block only uses a thread-safe channel sender.
    unsafe {
        let _: () = msg_send![device, requestAccessForMediaType: AVMediaTypeAudio, completionHandler: &*completion];
    }
    match permission.recv().await {
        Ok(true) => Ok(()),
        Ok(false) => Err(AccessError::Denied),
        Err(_) => Err(AccessError::Unavailable),
    }
}
