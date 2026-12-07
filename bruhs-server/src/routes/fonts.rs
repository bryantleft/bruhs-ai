//! The Monaspace web fonts the server's own pages (the workbench, the task
//! board) name in their `@font-face` rules. Only these three files are
//! served, from the binary (SIL OFL, see `assets/fonts/LICENSE`); any other
//! name is 404, so no path reaches the disk.
use axum::{
    extract::Path,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};

/// The route the pages' `@font-face` URLs use.
pub const PATH: &str = "/fonts/{name}";

/// The file names served, with their bytes: Argon for chrome, Neon for
/// content, Xenon for headings.
const FONTS: [(&str, &[u8]); 3] = [
    (
        "MonaspaceArgonVariable.woff2",
        include_bytes!("../../assets/fonts/MonaspaceArgonVariable.woff2"),
    ),
    (
        "MonaspaceNeonVariable.woff2",
        include_bytes!("../../assets/fonts/MonaspaceNeonVariable.woff2"),
    ),
    (
        "MonaspaceXenonVariable.woff2",
        include_bytes!("../../assets/fonts/MonaspaceXenonVariable.woff2"),
    ),
];

/// The bytes never change within a build, and a new build that changes a
/// font changes its name upstream, so a browser may keep them for a year.
const CACHE: &str = "public, max-age=31536000, immutable";

pub async fn font(Path(name): Path<String>) -> Response {
    let Some((_, bytes)) = FONTS.iter().find(|(file, _)| *file == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("font/woff2")),
            (header::CACHE_CONTROL, HeaderValue::from_static(CACHE)),
        ],
        *bytes,
    )
        .into_response()
}

/// A router with just the font route, for routers that don't share state.
pub fn router<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new().route(PATH, get(font))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::to_bytes;

    #[tokio::test]
    async fn serves_each_page_font_as_woff2_and_nothing_else() {
        for (name, _) in FONTS {
            let response = font(Path(name.to_owned())).await;
            assert_eq!(response.status(), StatusCode::OK, "{name}");
            assert_eq!(response.headers()[header::CONTENT_TYPE], "font/woff2");
            assert!(response.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable"));
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert!(body.starts_with(b"wOF2"), "{name}");
        }
        for name in [
            "MonaspaceRadonVariable.woff2",
            "../Cargo.toml",
            "",
            "monaspaceneonvariable.woff2",
        ] {
            let response = font(Path(name.to_owned())).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{name}");
        }
    }

    /// Every font a page names is one this route serves.
    #[test]
    fn pages_name_only_served_fonts() {
        for page in [
            include_str!("workbench.html"),
            include_str!("coordination/remote.html"),
        ] {
            let named: Vec<_> = page
                .split("url(/fonts/")
                .skip(1)
                .filter_map(|rest| rest.split(')').next())
                .collect();
            assert_eq!(named.len(), FONTS.len());
            for name in named {
                assert!(FONTS.iter().any(|(file, _)| *file == name), "{name}");
            }
        }
    }
}
