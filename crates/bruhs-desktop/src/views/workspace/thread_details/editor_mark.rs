use super::*;

pub(super) fn editor_mark(id: &str) -> AnyElement {
    editor_mark_sized(id, 16.)
}

pub(super) fn editor_mark_sized(id: &str, size: f32) -> AnyElement {
    EditorMark(id.to_owned().into(), size).into_any_element()
}

#[derive(IntoElement)]
struct EditorMark(SharedString, f32);

impl RenderOnce for EditorMark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        #[cfg(target_os = "macos")]
        if let Some(Some(image)) = _window.use_asset::<AppIcon>(&self.0, _cx) {
            return img(image)
                .size(px(self.1))
                .flex_none()
                .object_fit(ObjectFit::Contain)
                .into_any_element();
        }

        let path = match self.0.as_ref() {
            "cursor" => assets::provider_logo_path(AgentProvider::Cursor),
            "antigravity" => assets::provider_logo_path(AgentProvider::Antigravity),
            "kiro" => "icons/kiro.svg",
            "finder" => assets::FOLDER_ICON_PATH,
            _ => assets::SQUARE_PEN_ICON_PATH,
        };
        svg()
            .path(path)
            .size(px(self.1))
            .flex_none()
            .into_any_element()
    }
}

/// GPUI loads and caches the installed app's artwork off the UI thread.
#[cfg(target_os = "macos")]
struct AppIcon;

#[cfg(target_os = "macos")]
impl gpui::Asset for AppIcon {
    type Source = SharedString;
    type Output = Option<Arc<gpui::Image>>;

    #[expect(
        clippy::manual_async_fn,
        reason = "an `async fn` would capture the `&mut App` argument, and GPUI needs a `'static` future"
    )]
    fn load(
        id: SharedString,
        _: &mut App,
    ) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        async move {
            use objc2::AnyThread;
            use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
            use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};

            objc2::rc::autoreleasepool(|_| {
                let target = crate::editors::target_by_id(&id)?;
                let path = crate::editors::app_path(target)?;
                let icon =
                    NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
                let mut bounds = NSRect::new(NSPoint::ZERO, NSSize::new(64., 64.));
                // SAFETY: AppKit may update the supplied rectangle during this call.
                let cg_image =
                    unsafe { icon.CGImageForProposedRect_context_hints(&mut bounds, None, None)? };
                let bitmap =
                    NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg_image);
                // SAFETY: An empty dictionary has no format-specific options.
                let png = unsafe {
                    bitmap.representationUsingType_properties(
                        NSBitmapImageFileType::PNG,
                        &NSDictionary::new(),
                    )?
                };
                Some(Arc::new(gpui::Image::from_bytes(
                    gpui::ImageFormat::Png,
                    png.to_vec(),
                )))
            })
        }
    }
}
