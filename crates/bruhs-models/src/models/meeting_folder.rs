//! Folders the user files meetings and meeting notes into: a name and the
//! items in it. One item can sit in several folders. Folders stay on this
//! device, beside the meeting notes.

use serde::{Deserialize, Serialize};

/// What the Meetings sidebar's New folder names a folder until renamed.
pub const NEW_FOLDER_NAME: &str = "New folder";
/// The longest folder name kept, in characters.
pub const FOLDER_NAME_MAX_CHARS: usize = 80;

/// A meeting or a meeting note, by id.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum MeetingFolderItem {
    Meeting(String),
    Note(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingFolder {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<MeetingFolderItem>,
}

impl MeetingFolder {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            items: Vec::new(),
        }
    }

    pub fn contains(&self, item: &MeetingFolderItem) -> bool {
        self.items.contains(item)
    }

    /// Files `item` here, or takes it out when it is already here. Returns
    /// whether it is in the folder now.
    pub fn toggle(&mut self, item: MeetingFolderItem) -> bool {
        if let Some(at) = self.items.iter().position(|filed| *filed == item) {
            self.items.remove(at);
            false
        } else {
            self.items.push(item);
            true
        }
    }

    pub fn meeting_ids(&self) -> impl Iterator<Item = &str> {
        self.items.iter().filter_map(|item| match item {
            MeetingFolderItem::Meeting(id) => Some(id.as_str()),
            MeetingFolderItem::Note(_) => None,
        })
    }

    pub fn note_ids(&self) -> impl Iterator<Item = &str> {
        self.items.iter().filter_map(|item| match item {
            MeetingFolderItem::Note(id) => Some(id.as_str()),
            MeetingFolderItem::Meeting(_) => None,
        })
    }

    /// The items here that still exist: a deleted meeting or note leaves
    /// no count behind.
    pub fn live_count(
        &self,
        meeting_exists: impl Fn(&str) -> bool,
        note_exists: impl Fn(&str) -> bool,
    ) -> usize {
        self.items
            .iter()
            .filter(|item| match item {
                MeetingFolderItem::Meeting(id) => meeting_exists(id),
                MeetingFolderItem::Note(id) => note_exists(id),
            })
            .count()
    }
}

/// A folder name from what the user typed: trimmed and capped, or `None`
/// when nothing is left, so a blank rename keeps the old name.
pub fn folder_name(input: &str) -> Option<String> {
    let name: String = input.trim().chars().take(FOLDER_NAME_MAX_CHARS).collect();
    let name = name.trim_end().to_string();
    (!name.is_empty()).then_some(name)
}

/// Takes a deleted item out of every folder.
pub fn forget_folder_item(folders: &mut [MeetingFolder], item: &MeetingFolderItem) {
    for folder in folders {
        folder.items.retain(|filed| filed != item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_toggles_in_and_out_and_sits_in_several_folders() {
        let mut design = MeetingFolder::new("a", "Design");
        let mut launch = MeetingFolder::new("b", "Launch");
        let standup = MeetingFolderItem::Meeting("m1".into());
        assert!(design.toggle(standup.clone()));
        assert!(launch.toggle(standup.clone()));
        assert!(design.contains(&standup) && launch.contains(&standup));
        assert!(
            !design.toggle(standup.clone()),
            "a second press takes it out"
        );
        assert!(!design.contains(&standup));
        assert!(launch.contains(&standup));
    }

    #[test]
    fn meetings_and_notes_list_apart_and_only_live_items_count() {
        let mut folder = MeetingFolder::new("a", "Design");
        folder.toggle(MeetingFolderItem::Meeting("m1".into()));
        folder.toggle(MeetingFolderItem::Note("n1".into()));
        folder.toggle(MeetingFolderItem::Meeting("gone".into()));
        assert_eq!(folder.meeting_ids().collect::<Vec<_>>(), ["m1", "gone"]);
        assert_eq!(folder.note_ids().collect::<Vec<_>>(), ["n1"]);
        assert_eq!(folder.live_count(|id| id == "m1", |_| true), 2);
    }

    #[test]
    fn a_name_is_trimmed_capped_and_never_blank() {
        assert_eq!(folder_name("  Design  ").as_deref(), Some("Design"));
        assert_eq!(folder_name("   "), None);
        let long = "x".repeat(FOLDER_NAME_MAX_CHARS + 20);
        assert_eq!(
            folder_name(&long).map(|name| name.chars().count()),
            Some(FOLDER_NAME_MAX_CHARS)
        );
    }

    #[test]
    fn a_deleted_item_leaves_every_folder() {
        let note = MeetingFolderItem::Note("n1".into());
        let mut folders = vec![MeetingFolder::new("a", "A"), MeetingFolder::new("b", "B")];
        for folder in &mut folders {
            folder.toggle(note.clone());
        }
        forget_folder_item(&mut folders, &note);
        assert!(folders.iter().all(|folder| folder.items.is_empty()));
    }

    #[test]
    fn folders_round_trip_and_an_empty_one_omits_its_items() {
        let mut folder = MeetingFolder::new("a", "Design");
        let empty = serde_json::to_string(&folder).expect("json");
        assert_eq!(empty, r#"{"id":"a","name":"Design"}"#);
        folder.toggle(MeetingFolderItem::Note("n1".into()));
        let json = serde_json::to_string(&folder).expect("json");
        assert_eq!(
            json,
            r#"{"id":"a","name":"Design","items":[{"kind":"note","id":"n1"}]}"#
        );
        assert_eq!(
            serde_json::from_str::<MeetingFolder>(&json).expect("parse"),
            folder
        );
    }
}
