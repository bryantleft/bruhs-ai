//! Shared path entry and completion for the desktop and web folder pickers.

/// The directory to list, followed by the unfinished folder name to filter on.
pub fn split_path(input: &str, windows: bool) -> (&str, &str) {
    let input = input.trim();
    if input == "~" {
        return (input, "");
    }
    let end = input
        .rfind(|c| c == '/' || (windows && c == '\\'))
        .map_or(0, |index| index + 1);
    input.split_at(end)
}

pub fn directory_input(path: &str, windows: bool) -> String {
    if path.ends_with('/') || (windows && path.ends_with('\\')) {
        path.to_owned()
    } else if windows && path != "~" {
        format!("{path}\\")
    } else {
        format!("{path}/")
    }
}

pub fn matches_folder(name: &str, prefix: &str) -> bool {
    prefix.is_empty() || name.to_lowercase().starts_with(&prefix.to_lowercase())
}

/// Whether the input names a new child of the directory whose rows are loaded.
pub fn needs_folder<'a>(
    input: &str,
    windows: bool,
    mut names: impl Iterator<Item = &'a str>,
) -> bool {
    let (_, leaf) = split_path(input, windows);
    !matches!(leaf, "" | "." | "..")
        && !names.any(|name| name == leaf || windows && name.eq_ignore_ascii_case(leaf))
}

pub enum Completion<'a> {
    Folder(&'a str),
    Prefix(&'a str),
}

/// Enter an exact or unique match. With several matches, extend their shared prefix.
pub fn complete<'a>(prefix: &str, names: impl Iterator<Item = &'a str>) -> Option<Completion<'a>> {
    let mut names = names.filter(|name| matches_folder(name, prefix));
    let first = names.next()?;
    if first == prefix {
        return Some(Completion::Folder(first));
    }
    let Some(second) = names.next() else {
        return Some(Completion::Folder(first));
    };
    let mut common = first;
    for name in std::iter::once(second).chain(names) {
        if name == prefix {
            return Some(Completion::Folder(name));
        }
        let length = common
            .chars()
            .zip(name.chars())
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .map(|(c, _)| c.len_utf8())
            .sum();
        common = &common[..length];
    }
    (common.len() > prefix.len()).then_some(Completion::Prefix(common))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_picker_splits_partial_paths_on_the_host_separator() {
        assert_eq!(split_path("~/code/bru", false), ("~/code/", "bru"));
        assert_eq!(split_path("~/code/", false), ("~/code/", ""));
        assert_eq!(split_path("~", false), ("~", ""));
        assert_eq!(split_path("C:\\code\\Bru", true), ("C:\\code\\", "Bru"));
        assert_eq!(split_path("my\\folder", false), ("", "my\\folder"));
    }

    #[test]
    fn project_picker_completes_the_shared_prefix_or_enters_a_match() {
        let names = ["bruhs-ai", "bruhs-site", "Desktop", "Équipe", "Étude"];
        assert!(matches!(
            complete("b", names.into_iter()),
            Some(Completion::Prefix("bruhs-"))
        ));
        assert!(matches!(
            complete("DESK", names.into_iter()),
            Some(Completion::Folder("Desktop"))
        ));
        assert!(matches!(complete("É", names.into_iter()), None));
    }
}
