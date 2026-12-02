use super::*;

#[test]
fn unresolved_catalog_does_not_claim_the_library_is_empty() {
    assert_eq!(
        Status::Pending.empty_message(),
        Some("Loading saved threads…")
    );
    assert_eq!(
        Status::Loading.empty_message(),
        Some("Loading saved threads…")
    );
    assert_eq!(
        Status::Failed.empty_message(),
        Some("Saved threads couldn’t be loaded.")
    );
    assert_eq!(Status::Ready.empty_message(), None);
}

fn thread(id: &str, project: &str) -> Thread {
    Thread {
        id: id.into(),
        title: id.into(),
        project_name: project.into(),
        updated_at: bruhs_models::EpochMs::new(1).unwrap(),
        project_path: None,
        project_settings_root: None,
        session_id: None,
        session_provider: None,
        fresh_session: false,
        branch: None,
        model: None,
        composer_model: None,
        pinned: false,
        settled: false,
        pin_rank: None,
        active_rank: None,
        snoozed_until_ms: None,
        goal: None,
        worktree_path: None,
        linked_pull: None,
        effort: None,
        run_locked: false,
        role: None,
        instructions_stamp: None,
        import_context: None,
        import_key: None,
        archived_at: None,
    }
}

#[test]
fn exact_link_selects_any_thread() {
    let rows = vec![thread("general", ""), thread("project", "Project")];
    assert_eq!(
        initial_selection(&rows, Some("project")),
        Some("project".into())
    );
    assert_eq!(
        initial_selection(&rows, Some("general")),
        Some("general".into())
    );
}

#[test]
fn missing_link_selects_first_thread_regardless_of_project() {
    let rows = vec![thread("project", "Project"), thread("general", "")];
    assert_eq!(
        initial_selection(&rows, Some("missing")),
        Some("project".into())
    );
    assert_eq!(initial_selection(&rows, None), Some("project".into()));
}

#[test]
fn empty_catalog_does_not_select_an_unknown_link() {
    assert_eq!(initial_selection(&[], Some("missing")), None);
}

#[test]
fn snapshot_merge_retains_latest_created_thread_fields() {
    let mut edits = InitialEdits::default();
    let first = thread("local", "");
    edits.edit(&first.id, Some(&first));
    let mut latest = first.clone();
    latest.project_path = Some("/project".into());
    latest.use_worktree("/checkout".into());
    latest.title = "Latest title".into();
    latest.pinned = true;
    latest.session_id = Some("synthetic-session".into());
    edits.edit(&latest.id, Some(&latest));
    let merged = edits.merge_by(vec![thread("saved", ""), first], |row| &row.id);
    assert_eq!(
        serde_json::to_value(&merged[1]).unwrap(),
        serde_json::to_value(latest).unwrap()
    );
}

#[test]
fn deleted_snapshot_record_is_not_resurrected() {
    let mut edits = InitialEdits::default();
    let deleted = thread("deleted", "");
    edits.edit(&deleted.id, Some(&deleted));
    edits.edit(&deleted.id, None);
    assert!(edits.merge_by(vec![deleted], |row| &row.id).is_empty());
}

#[test]
fn archived_threads_load_apart_newest_archive_first() {
    let at = |ms| Some(bruhs_models::EpochMs::new(ms).unwrap());
    let mut old = thread("old", "");
    old.archived_at = at(10);
    let mut recent = thread("recent", "");
    recent.archived_at = at(20);
    let (archived, live) =
        split_archived(vec![old, thread("live", ""), recent, thread("other", "")]);
    assert_eq!(
        archived.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["recent", "old"]
    );
    assert_eq!(
        live.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["live", "other"],
        "the live list keeps its order"
    );
}

#[test]
fn archived_at_round_trips_and_older_records_are_live() {
    let mut archived = thread("a", "");
    archived.archived_at = Some(bruhs_models::EpochMs::new(42).unwrap());
    let json = serde_json::to_value(&archived).unwrap();
    assert_eq!(json["archived_at"], 42);
    assert_eq!(serde_json::from_value::<Thread>(json).unwrap(), archived);
    let live = serde_json::to_value(thread("b", "")).unwrap();
    assert!(
        live.get("archived_at").is_none(),
        "live records stay as they were"
    );
    assert_eq!(
        serde_json::from_value::<Thread>(live).unwrap().archived_at,
        None
    );
}
