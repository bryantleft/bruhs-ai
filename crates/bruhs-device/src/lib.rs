//! Platform services used by the native companion.
pub struct DeviceStore;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(not(target_vendor = "apple"))]
mod unsupported {
    use super::DeviceStore;
    use bruhs_mobile_client::{vault::SecretStore, ClientResult, Failure, FailureKind};
    fn unavailable() -> Failure {
        Failure::new(
            FailureKind::Storage,
            "Secure storage is unavailable on this device.",
        )
    }
    impl SecretStore for DeviceStore {
        fn get(&self, _: &str) -> ClientResult<Option<Vec<u8>>> {
            Err(unavailable())
        }
        fn set(&self, _: &str, _: &[u8]) -> ClientResult<()> {
            Err(unavailable())
        }
        fn remove(&self, _: &str) -> ClientResult<()> {
            Err(unavailable())
        }
    }
}

#[derive(Clone, Copy)]
pub enum Picker {
    Document,
    Photo,
    Camera,
}
pub struct PickedFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[cfg(target_os = "ios")]
mod picker;
#[cfg(target_os = "ios")]
pub use picker::{pick_file, scan_pairing_code, text_scale};
#[cfg(not(target_os = "ios"))]
pub fn text_scale() -> f32 {
    1.0
}
#[cfg(not(target_os = "ios"))]
pub async fn pick_file(_: Picker) -> bruhs_mobile_client::ClientResult<Option<PickedFile>> {
    Err(bruhs_mobile_client::Failure::new(
        bruhs_mobile_client::FailureKind::Invalid,
        "This device has no mobile picker.",
    ))
}
#[cfg(not(target_os = "ios"))]
pub async fn scan_pairing_code() -> bruhs_mobile_client::ClientResult<Option<String>> {
    Err(bruhs_mobile_client::Failure::new(
        bruhs_mobile_client::FailureKind::Invalid,
        "Camera scanning is unavailable on this device. Paste the pairing link.",
    ))
}

#[cfg(target_os = "ios")]
mod speech;
#[cfg(target_os = "ios")]
pub use speech::{authorize_dictation, Dictation};
#[cfg(not(target_os = "ios"))]
mod speech {
    use bruhs_mobile_client::{ClientResult, Failure, FailureKind};
    fn unavailable() -> Failure {
        Failure::new(
            FailureKind::Invalid,
            "Offline dictation is unavailable on this device.",
        )
    }
    pub struct Dictation;
    pub async fn authorize_dictation() -> ClientResult<()> {
        Err(unavailable())
    }
    impl Dictation {
        pub fn start() -> ClientResult<Self> {
            Err(unavailable())
        }
        pub async fn finish(self) -> ClientResult<String> {
            Err(unavailable())
        }
    }
}
#[cfg(not(target_os = "ios"))]
pub use speech::{authorize_dictation, Dictation};

/// Tactile feedback after a local selection succeeds.
pub fn selection_feedback() {
    #[cfg(target_os = "ios")]
    if let Some(main) = objc2::MainThreadMarker::new() {
        objc2_ui_kit::UISelectionFeedbackGenerator::new(main).selectionChanged();
    }
}
