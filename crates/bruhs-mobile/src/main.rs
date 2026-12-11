use std::borrow::Cow;

mod companion;
use bruhs_ui::Root;
use companion::Companion;
use gpui::{prelude::*, *};
struct MobileAssets;
impl AssetSource for MobileAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(bruhs_ui::icons::load(path).map(Cow::Borrowed))
    }
    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(bruhs_ui::icons::ALL_PATHS
            .iter()
            .copied()
            .filter(|p| p.starts_with(path))
            .map(Into::into)
            .collect())
    }
}

fn sync_appearance(window: &mut Window, cx: &mut App) {
    use bruhs_ui::theme::{Theme, ThemeMode};
    let dark = matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    #[cfg(target_os = "ios")]
    gpui_ios::ios::set_status_bar_style(if dark {
        gpui_ios::StatusBarContentStyle::Light
    } else {
        gpui_ios::StatusBarContentStyle::Dark
    });
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        Some(window),
        cx,
    );
}

fn main() {
    let app = gpui_platform::application().with_assets(MobileAssets);
    let (links, incoming) = async_channel::bounded(8);
    app.on_open_urls(move |urls| {
        for url in urls {
            let _ = links.try_send(url);
        }
    });
    app.run(move |cx| {
        bruhs_ui::init(cx);
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!(
                    "../../bruhs-desktop/assets/fonts/MonaspaceArgon-Regular.otf"
                )),
                Cow::Borrowed(include_bytes!(
                    "../../bruhs-desktop/assets/fonts/MonaspaceArgonTracked-Medium.ttf"
                )),
                Cow::Borrowed(include_bytes!(
                    "../../bruhs-desktop/assets/fonts/MonaspaceXenon-Medium.otf"
                )),
                Cow::Borrowed(include_bytes!(
                    "../../bruhs-desktop/assets/fonts/MonaspaceNeon-Regular.otf"
                )),
            ])
            .expect("register bundled Monaspace fonts");
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(390.), px(844.)),
                cx,
            ))),
            ..WindowOptions::default()
        };
        cx.open_window(options, move |window, cx| {
            sync_appearance(window, cx);
            window.observe_window_appearance(sync_appearance).detach();
            let view = cx.new(|cx| Companion::new(window, cx));
            // Let the simulator build wait for the first presented window.
            #[cfg(all(target_os = "ios", debug_assertions))]
            if let Some(nonce) = std::env::var("BRUHS_SMOKE_ID")
                .ok()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            {
                window.on_next_frame(move |window, _| {
                    window.on_next_frame(move |_, _| {
                        let _ = std::fs::write(
                            std::env::temp_dir().join(format!("bruhs-frame-{nonce}")),
                            [],
                        );
                    });
                });
            }
            let weak = view.downgrade();
            cx.spawn(async move |cx| {
                while let Ok(url) = incoming.recv().await {
                    if weak
                        .update_in(cx, |view, window, cx| view.open_link(&url, window, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("open companion window");
        cx.activate(true);
    });
}
