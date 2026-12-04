//! Launch targets for a local project directory.
use bruhs_core::editor::{editor_cli, open_editor, EditorError};
use bruhs_models::logic::editor::{editor_by_id, EditorDefinition, EDITORS};
use std::path::Path;

#[cfg(target_os = "macos")]
const FINDER: EditorDefinition = EditorDefinition {
    id: "finder",
    label: "Finder",
    commands: &[],
    base_args: &[],
    launch_style: bruhs_models::logic::editor::LaunchStyle::DirectPath,
    mac_app: Some("Finder"),
    family: bruhs_models::logic::editor::EditorFamily::Other,
};

#[cfg(target_os = "macos")]
pub(crate) fn app_path(editor: &EditorDefinition) -> Option<std::path::PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    let name = NSString::from_str(editor.mac_app?);
    // Resolve the same application name that the shared launcher passes to "open -a".
    #[expect(
        deprecated,
        reason = "AppKit's replacement looks up bundle identifiers; this resolves an application by name, as `open -a` does"
    )]
    NSWorkspace::sharedWorkspace()
        .fullPathForApplication(&name)
        .map(|path| std::path::PathBuf::from(path.to_string()))
        .filter(|path| path.is_dir())
}

/// Run on a background thread. Launch Services also finds app bundles outside /Applications.
pub(crate) fn installed() -> Vec<&'static EditorDefinition> {
    let targets = EDITORS.iter();
    #[cfg(target_os = "macos")]
    let targets = targets.chain([&FINDER]);

    targets
        .filter(|target| {
            #[cfg(target_os = "macos")]
            if app_path(target).is_some() {
                return true;
            }
            editor_cli(target).is_some()
        })
        .collect()
}

pub(crate) fn target_by_id(id: &str) -> Option<&'static EditorDefinition> {
    #[cfg(target_os = "macos")]
    if id == FINDER.id {
        return Some(&FINDER);
    }
    editor_by_id(id)
}

pub(crate) fn open(
    id: &str,
    path: &Path,
    line: Option<u32>,
) -> Result<&'static EditorDefinition, EditorError> {
    let target = target_by_id(id).ok_or(EditorError::UnknownEditor)?;
    open_editor(target, path, line)?;
    Ok(target)
}
