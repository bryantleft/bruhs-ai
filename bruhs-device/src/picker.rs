use super::{PickedFile, Picker};
use bruhs_mobile_client::{ClientResult, Failure, FailureKind};
use bruhs_models::logic::attachments::MAX_FILE_BYTES;
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_foundation::{NSArray, NSDictionary, NSObject, NSObjectProtocol, NSURL};
use objc2_ui_kit::*;
use objc2_uniform_type_identifiers::UTTypeData;
use std::{fs::File, io::Read};

type PickResult = ClientResult<Option<PickedFile>>;
fn error(message: &str) -> Failure {
    Failure::new(FailureKind::Invalid, message)
}
pub fn text_scale() -> f32 {
    use bruhs_models::num::ToFloatLossy as _;
    (UIFontMetrics::defaultMetrics().scaledValueForValue(100.) / 100.).to_f32_lossy()
}

struct Selection {
    tx: async_channel::Sender<PickResult>,
}
define_class!(
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    #[name = "BruhsFileSelection"]
    #[ivars=Selection]
    struct PickerDelegate;
    unsafe impl NSObjectProtocol for PickerDelegate {}
    unsafe impl UIDocumentPickerDelegate for PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn selected_files(&self, _: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            self.complete(
                urls.firstObject()
                    .map_or(Ok(None), |url| read_document(&url).map(Some)),
            );
        }
        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled_files(&self, _: &UIDocumentPickerViewController) {
            self.complete(Ok(None));
        }
    }
    unsafe impl UINavigationControllerDelegate for PickerDelegate {}
    unsafe impl UIImagePickerControllerDelegate for PickerDelegate {
        #[unsafe(method(imagePickerController:didFinishPickingMediaWithInfo:))]
        unsafe fn selected_photo(
            &self,
            picker: &UIImagePickerController,
            info: &NSDictionary<UIImagePickerControllerInfoKey, AnyObject>,
        ) {
            // SAFETY: UIKit supplies the immutable dictionary key for the original UIImage.
            let file = info
                .objectForKey(unsafe { UIImagePickerControllerOriginalImage })
                .and_then(|image| image.downcast::<UIImage>().ok())
                .and_then(|image| image.jpeg_representation(0.9))
                .filter(|data| u64::try_from(data.len()).is_ok_and(|n| n <= MAX_FILE_BYTES))
                .map(|data| PickedFile {
                    name: "photo.jpg".into(),
                    bytes: data.to_vec(),
                });
            picker.dismissViewControllerAnimated_completion(true, None);
            self.complete(
                file.map(Some)
                    .ok_or_else(|| error("The image could not be read within the 50 MiB limit.")),
            );
        }
        #[unsafe(method(imagePickerControllerDidCancel:))]
        fn cancelled_photo(&self, picker: &UIImagePickerController) {
            picker.dismissViewControllerAnimated_completion(true, None);
            self.complete(Ok(None));
        }
    }
);
impl PickerDelegate {
    fn complete(&self, result: PickResult) {
        let _ = self.ivars().tx.try_send(result);
    }
}
fn read_document(url: &NSURL) -> ClientResult<PickedFile> {
    // SAFETY: iOS supplied this URL through the document picker. Every successful
    // security-scope acquisition is balanced before returning.
    let scoped = unsafe { url.startAccessingSecurityScopedResource() };
    let result = (|| {
        let path = url
            .path()
            .filter(|_| url.isFileURL())
            .ok_or_else(|| error("The picker returned an unreadable file."))?
            .to_string();
        let path = std::path::Path::new(&path);
        let file = File::open(path).map_err(|_| error("The selected file could not be opened."))?;
        if file.metadata().is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
            return Err(error("Files can be up to 50 MiB."));
        }
        let mut bytes = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| error("The selected file could not be read."))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            return Err(error("Files can be up to 50 MiB."));
        }
        Ok(PickedFile {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            bytes,
        })
    })();
    if scoped {
        // SAFETY: balances the successful start above on the same URL.
        unsafe {
            url.stopAccessingSecurityScopedResource();
        }
    }
    result
}
pub async fn pick_file(kind: Picker) -> PickResult {
    let mtm =
        MainThreadMarker::new().ok_or_else(|| error("The picker requires the active window."))?;
    let root = UIApplication::sharedApplication(mtm)
        .connectedScenes()
        .iter()
        .find_map(|scene| {
            scene
                .downcast::<UIWindowScene>()
                .ok()?
                .keyWindow()?
                .rootViewController()
        })
        .ok_or_else(|| error("The active window is unavailable."))?;
    if root.presentedViewController().is_some() {
        return Err(error("Finish the open picker first."));
    }
    let (tx, rx) = async_channel::bounded(1);
    let allocated = PickerDelegate::alloc(mtm).set_ivars(Selection { tx });
    // SAFETY: allocated is an initialized-ivars NSObject subclass.
    let delegate: Retained<PickerDelegate> = unsafe { msg_send![super(allocated), init] };
    let sheet = match kind {
        Picker::Document => {
            // SAFETY: this framework constant is a retained system content type.
            let types = NSArray::from_slice(&[unsafe { UTTypeData }]);
            let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
                UIDocumentPickerViewController::alloc(mtm),
                &types,
                false,
            );
            picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            picker.into_super()
        }
        Picker::Photo | Picker::Camera => {
            #[expect(
                deprecated,
                reason = "The single-image picker shares its camera and photo callbacks on iOS 15"
            )]
            let source = if matches!(kind, Picker::Camera) {
                UIImagePickerControllerSourceType::Camera
            } else {
                UIImagePickerControllerSourceType::PhotoLibrary
            };
            if !UIImagePickerController::isSourceTypeAvailable(source, mtm) {
                return Err(error("This camera or photo library is unavailable."));
            }
            let picker = UIImagePickerController::new(mtm);
            picker.setSourceType(source);
            // SAFETY: our delegate implements both required protocols and is retained until dismissal.
            unsafe {
                picker.setDelegate(Some(&delegate));
            }
            picker.into_super().into_super()
        }
    };
    sheet.setModalInPresentation(true);
    root.presentViewController_animated_completion(&sheet, true, None);
    let result = rx
        .recv()
        .await
        .map_err(|_| error("The picker was interrupted."))?;
    drop(delegate);
    result
}
pub async fn scan_pairing_code() -> ClientResult<Option<String>> {
    let Some(file) = pick_file(Picker::Camera).await? else {
        return Ok(None);
    };
    let (send, receive) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = send.send_blocking(decode_pairing_image(&file.bytes));
    });
    receive
        .recv()
        .await
        .map_err(|_| error("The camera image could not be decoded."))?
}
fn decode_pairing_image(bytes: &[u8]) -> ClientResult<Option<String>> {
    let image = image::load_from_memory(bytes)
        .map_err(|_| error("Could not read the camera image."))?
        .into_luma8();
    let mut image = rqrr::PreparedImage::prepare(image);
    let mut codes = image
        .detect_grids()
        .into_iter()
        .filter_map(|grid| grid.decode().ok().map(|(_, text)| text));
    let code = codes
        .next()
        .ok_or_else(|| error("No QR code found. Frame the pairing code and try again."))?;
    if codes.next().is_some() {
        return Err(error("Frame only one pairing code."));
    }
    Ok(Some(code))
}
