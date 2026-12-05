use super::*;

mod board;
mod handoffs;
mod wakes;

fn fixture(parent_id: Option<ThreadId>, state: TaskState) -> CoordinatedTask {
    CoordinatedTask {
        id: ThreadId::new_v4(),
        work_item_origin: None,
        parent_id,
        source_context: vec![],
        source_revision: None,
        relationship: Relationship::Root,
        title: "Test task".into(),
        project_path: "/project".into(),
        working_path: "/project/worktree".into(),
        model: "claude-sonnet-4-5".into(),
        effort: None,
        execution_timeout_seconds: None,
        permission_mode: PermissionMode::Plan,
        spec_id: None,
        spec_revision: None,
        state,
        messages: vec![TaskMessage {
            role: "user".into(),
            text: "Inspect the project".into(),
            at: EpochMs::now(),
        }],
        live_output: String::new(),
        error: None,
        session_id: None,
        approvals: vec![],
        created_at: EpochMs::now(),
        updated_at: EpochMs::now(),
        resume_at: None,
        auto_resume_on_limit: false,
        limit_reported: false,
        archived_at: None,
        removed_worktree: None,
    }
}

async fn runtime(root: &Path, tasks: Vec<CoordinatedTask>) -> CoordinationRuntime {
    let mut data = Data::default();
    for task in tasks {
        data.tasks.insert(task.id.clone(), task);
    }
    let path = root.join("tasks.json");
    std::fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    CoordinationRuntime::open(path, Arc::new(crate::AppState::new()))
        .await
        .unwrap()
}

#[tokio::test]
async fn settled_task_effort_is_durable_but_active_or_invalid_changes_are_refused() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let original = fixture(None, TaskState::Completed);
    let id = original.id.clone();
    let runtime = runtime(root.path(), vec![original]).await;
    runtime
        .command(CoordinationCommand::SetEffort {
            id: id.clone(),
            effort: Some("high".into()),
        })
        .await
        .unwrap();
    let saved = runtime.task(&id).await.unwrap();
    assert_eq!(saved.effort.as_deref(), Some("high"));
    assert_eq!(saved.state, TaskState::Completed);
    assert_eq!(saved.permission_mode, PermissionMode::Plan);
    assert_eq!(saved.messages.len(), 1);
    assert!(saved.session_id.is_none());
    let bytes = std::fs::read(root.path().join("tasks.json")).unwrap();
    assert!(runtime
        .command(CoordinationCommand::SetEffort {
            id: id.clone(),
            effort: Some("turbo".into())
        })
        .await
        .is_err());
    assert_eq!(
        std::fs::read(root.path().join("tasks.json")).unwrap(),
        bytes
    );
    drop(runtime);
    let reopened = CoordinationRuntime::open(
        root.path().join("tasks.json"),
        Arc::new(crate::AppState::new()),
    )
    .await
    .unwrap();
    assert_eq!(
        reopened.task(&id).await.unwrap().effort.as_deref(),
        Some("high")
    );
    {
        let mut data = reopened.0.data.lock().await;
        data.tasks.get_mut(&id).unwrap().state = TaskState::Running;
    }
    assert!(reopened
        .command(CoordinationCommand::SetEffort {
            id: id.clone(),
            effort: None
        })
        .await
        .is_err());
    assert_eq!(
        reopened.task(&id).await.unwrap().effort.as_deref(),
        Some("high")
    );
    {
        let mut data = reopened.0.data.lock().await;
        data.tasks.get_mut(&id).unwrap().state = TaskState::Completed;
    }
    reopened
        .command(CoordinationCommand::SetEffort {
            id: id.clone(),
            effort: None,
        })
        .await
        .unwrap();
    assert!(reopened.task(&id).await.unwrap().effort.is_none());
    drop(reopened);
}

#[tokio::test]
async fn completion_is_durable_and_a_restart_never_replays_active_work() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let first = fixture(None, TaskState::Completed);
    let interrupted = fixture(None, TaskState::Running);
    let task_id = first.id.clone();
    let interrupted_id = interrupted.id.clone();
    let runtime = runtime(root.path(), vec![first, interrupted]).await;
    assert_eq!(
        runtime.task(&interrupted_id).await.unwrap().state,
        TaskState::Interrupted
    );
    runtime
        .observe(&task_id, crate::QueryEvent::Text("Verified result".into()))
        .await
        .unwrap();
    runtime
        .finish(&task_id, TaskState::Completed, None)
        .await
        .unwrap();
    drop(runtime);
    let reopened = CoordinationRuntime::open(
        root.path().join("tasks.json"),
        Arc::new(crate::AppState::new()),
    )
    .await
    .unwrap();
    let result = reopened.task(&task_id).await.unwrap();
    assert_eq!(result.messages.last().unwrap().text, "Verified result");
    assert_eq!(result.state, TaskState::Completed);
    assert_eq!(
        reopened.task(&interrupted_id).await.unwrap().state,
        TaskState::Interrupted
    );
    drop(reopened);
}

#[tokio::test]
async fn cancelling_a_parent_cancels_only_its_descendants_and_clears_schedules() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let parent = fixture(None, TaskState::Completed);
    let child = fixture(Some(parent.id.clone()), TaskState::Completed);
    let unrelated = fixture(None, TaskState::Completed);
    let parent_id = parent.id.clone();
    let child_id = child.id.clone();
    let other_id = unrelated.id.clone();
    let runtime = runtime(root.path(), vec![parent, child, unrelated]).await;
    {
        let mut data = runtime.0.data.lock().await;
        for id in [&parent_id, &child_id, &other_id] {
            let task = data.tasks.get_mut(id).unwrap();
            task.state = TaskState::Running;
            task.resume_at = Some(EpochMs::now());
        }
        drop(data);
    }
    runtime.cancel(&parent_id).await.unwrap();
    assert_eq!(
        runtime.task(&parent_id).await.unwrap().state,
        TaskState::Cancelled
    );
    assert_eq!(
        runtime.task(&child_id).await.unwrap().state,
        TaskState::Cancelled
    );
    assert!(runtime.task(&child_id).await.unwrap().resume_at.is_none());
    assert_eq!(
        runtime.task(&other_id).await.unwrap().state,
        TaskState::Running
    );
    drop(runtime);
}

#[tokio::test]
async fn guests_cannot_act_or_read_other_tasks_and_messages_wait_for_owner_review() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let shared = fixture(None, TaskState::Completed);
    let other = fixture(None, TaskState::Completed);
    let shared_id = shared.id.clone();
    let other_id = other.id.clone();
    let runtime = runtime(root.path(), vec![shared, other]).await;
    let issued = runtime
        .issue_access(
            AccessScope::Guest {
                task_id: shared_id.clone(),
            },
            60,
        )
        .await
        .unwrap();
    let scope = runtime.authorize(&issued.token).await.unwrap();
    let visible = runtime.scoped_snapshot(&scope).await.unwrap();
    assert_eq!(visible.tasks.len(), 1);
    assert_eq!(visible.tasks[0].id, shared_id);
    assert!(visible.tasks[0].working_path.is_empty());
    assert!(runtime
        .scoped_command(&scope, CoordinationCommand::Cancel { id: other_id })
        .await
        .is_err());
    runtime
        .propose(&scope, "Please explain the result".into())
        .await
        .unwrap();
    assert_eq!(runtime.task(&shared_id).await.unwrap().messages.len(), 1);
    assert_eq!(runtime.snapshot().await.guest_proposals.len(), 1);
    let raw = std::fs::read_to_string(root.path().join("tasks.json")).unwrap();
    assert!(!raw.contains(&issued.token));
    runtime.revoke_access(&issued.grant.id).await.unwrap();
    assert!(runtime.authorize(&issued.token).await.is_err());
    drop(runtime);
}

#[tokio::test]
async fn a_second_process_cannot_take_over_an_open_task_store() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let runtime = runtime(root.path(), vec![]).await;
    assert!(CoordinationRuntime::open(
        root.path().join("tasks.json"),
        Arc::new(crate::AppState::new())
    )
    .await
    .is_err());
    drop(runtime);
    assert!(CoordinationRuntime::open(
        root.path().join("tasks.json"),
        Arc::new(crate::AppState::new())
    )
    .await
    .is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn task_authority_unlocks_only_after_the_last_owner_even_with_an_inherited_descriptor() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let runtime = runtime(root.path(), vec![]).await;
    let retained = runtime.clone();
    // dup retains the same file description as fork inheritance, without an
    // unsafe fork in this multithreaded test process.
    let inherited = runtime.0._lock.0.try_clone().unwrap();
    let path = root.path().join("tasks.json");
    drop(runtime);
    assert!(
        CoordinationRuntime::open(path.clone(), Arc::new(crate::AppState::new()))
            .await
            .is_err()
    );
    drop(retained);
    let reopened = CoordinationRuntime::open(path.clone(), Arc::new(crate::AppState::new()))
        .await
        .unwrap();
    drop(inherited);
    assert!(
        CoordinationRuntime::open(path.clone(), Arc::new(crate::AppState::new()))
            .await
            .is_err()
    );
    drop(reopened);
    assert!(
        CoordinationRuntime::open(path, Arc::new(crate::AppState::new()))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn stale_spec_revision_cannot_overwrite_a_newer_specification() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let runtime = runtime(root.path(), vec![]).await;
    let project_path = root.path().to_string_lossy().into_owned();
    runtime
        .command(CoordinationCommand::SaveSpec {
            id: None,
            project_path: project_path.clone(),
            title: "Contract".into(),
            content: "Keep the original behavior".into(),
            expected_revision: 0,
        })
        .await
        .unwrap();
    let saved = runtime.snapshot().await.specs[0].clone();
    assert!(runtime
        .command(CoordinationCommand::SaveSpec {
            id: Some(saved.id),
            project_path,
            title: "Contract".into(),
            content: "Stale edits".into(),
            expected_revision: 0
        })
        .await
        .is_err());
    assert_eq!(
        runtime.snapshot().await.specs[0].content,
        "Keep the original behavior"
    );
    drop(runtime);
}

#[tokio::test]
async fn a_side_chat_reads_the_parent_worktree_and_uses_a_frozen_source_point() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let project = bruhs_os::temp::tempdir().unwrap();
    let worktree = bruhs_os::temp::tempdir().unwrap();
    let mut parent = fixture(None, TaskState::Completed);
    parent.project_path = project
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    parent.working_path = worktree.path().to_string_lossy().into_owned();
    let parent_id = parent.id.clone();
    let runtime = runtime(root.path(), vec![parent.clone()]).await;
    let permits = runtime
        .0
        .slots
        .acquire_many(u32::try_from(runtime.0.capacity).unwrap())
        .await
        .unwrap();
    let id = runtime
        .create(
            NewTask {
                title: "Question".into(),
                project_path: parent.project_path,
                prompt: "Explain the current changes".into(),
                model: parent.model,
                effort: None,
                execution_timeout_seconds: None,
                permission_mode: PermissionMode::Plan,
                isolation: Isolation::Shared,
                spec_id: None,
            },
            Some(parent_id.clone()),
            Relationship::SideChat,
        )
        .await
        .unwrap();
    {
        let mut data = runtime.0.data.lock().await;
        data.tasks
            .get_mut(&parent_id)
            .unwrap()
            .messages
            .push(TaskMessage {
                role: "assistant".into(),
                text: "Newer answer".into(),
                at: EpochMs::now(),
            });
        drop(data);
    }
    let child = runtime.task(&id).await.unwrap();
    runtime.cancel(&id).await.unwrap();
    drop(permits);
    drop(runtime);
    assert_eq!(child.working_path, parent.working_path);
    assert_eq!(child.source_context.len(), 1);
    assert!(child.source_revision.is_some());
}

#[test]
fn an_approval_answer_cannot_resurrect_a_task_that_completed_concurrently() {
    for state in [
        TaskState::Completed,
        TaskState::Cancelled,
        TaskState::WaitingChild,
    ] {
        let mut task = fixture(None, state);
        task.approvals.push(PendingApproval {
            id: "approval".into(),
            tool: "fixture".into(),
            input: serde_json::json!({}),
        });
        answered_approval(&mut task, "approval");
        assert!(task.approvals.is_empty());
        assert_eq!(task.state, state);
    }
    let mut task = fixture(None, TaskState::WaitingApproval);
    answered_approval(&mut task, "approval");
    assert_eq!(task.state, TaskState::Running);
}

#[tokio::test]
async fn nested_delegation_yields_slots_and_restores_each_parent_on_a_one_slot_host() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let parent = fixture(None, TaskState::Completed);
    let child = fixture(Some(parent.id.clone()), TaskState::Completed);
    let grandchild = fixture(Some(child.id.clone()), TaskState::Completed);
    let ids = [parent.id.clone(), child.id.clone(), grandchild.id.clone()];
    let mut runtime = runtime(root.path(), vec![parent, child, grandchild]).await;
    Arc::get_mut(&mut runtime.0).unwrap().slots = Arc::new(Semaphore::new(1));
    {
        let mut data = runtime.0.data.lock().await;
        for id in &ids {
            data.tasks.get_mut(id).unwrap().state = TaskState::Running;
        }
        drop(data);
    }
    for id in &ids {
        runtime
            .0
            .cancels
            .lock()
            .await
            .insert(id.clone(), watch::channel(false).0);
    }
    let parent_slot = wait::RunSlot::hold(
        runtime.clone(),
        ids[0].clone(),
        runtime.0.slots.clone().acquire_owned().await.unwrap(),
    )
    .unwrap();
    let first = {
        let runtime = runtime.clone();
        let ids = ids.clone();
        tokio::spawn(async move { runtime.wait_for_child(&ids[0], &ids[1]).await })
    };
    let child_permit = tokio::time::timeout(
        crate::capture_client::REQUEST_TIMEOUT,
        runtime.0.slots.clone().acquire_owned(),
    )
    .await
    .unwrap()
    .unwrap();
    let child_slot = wait::RunSlot::hold(runtime.clone(), ids[1].clone(), child_permit).unwrap();
    let second = {
        let runtime = runtime.clone();
        let ids = ids.clone();
        tokio::spawn(async move { runtime.wait_for_child(&ids[1], &ids[2]).await })
    };
    let grandchild_permit = tokio::time::timeout(
        crate::capture_client::REQUEST_TIMEOUT,
        runtime.0.slots.clone().acquire_owned(),
    )
    .await
    .unwrap()
    .unwrap();
    let grandchild_slot =
        wait::RunSlot::hold(runtime.clone(), ids[2].clone(), grandchild_permit).unwrap();
    runtime
        .finish(&ids[2], TaskState::Completed, None)
        .await
        .unwrap();
    drop(grandchild_slot);
    assert_eq!(second.await.unwrap().unwrap().state, TaskState::Completed);
    assert_eq!(
        runtime.task(&ids[1]).await.unwrap().state,
        TaskState::Running
    );
    assert_eq!(runtime.0.slots.available_permits(), 0);
    runtime
        .finish(&ids[1], TaskState::Completed, None)
        .await
        .unwrap();
    drop(child_slot);
    assert_eq!(first.await.unwrap().unwrap().state, TaskState::Completed);
    assert_eq!(
        runtime.task(&ids[0]).await.unwrap().state,
        TaskState::Running
    );
    assert_eq!(runtime.0.slots.available_permits(), 0);
    drop(parent_slot);
    assert_eq!(runtime.0.slots.available_permits(), 1);
    drop(runtime);
}

#[tokio::test]
async fn disconnecting_a_parked_wait_stops_the_parent_instead_of_losing_its_slot() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let parent = fixture(None, TaskState::Completed);
    let child = fixture(Some(parent.id.clone()), TaskState::Completed);
    let parent_id = parent.id.clone();
    let child_id = child.id.clone();
    let runtime = runtime(root.path(), vec![parent, child]).await;
    {
        let mut data = runtime.0.data.lock().await;
        data.tasks.get_mut(&parent_id).unwrap().state = TaskState::Running;
        data.tasks.get_mut(&child_id).unwrap().state = TaskState::Running;
        drop(data);
    }
    let (cancel, mut cancelled) = watch::channel(false);
    runtime
        .0
        .cancels
        .lock()
        .await
        .insert(parent_id.clone(), cancel);
    let slot = wait::RunSlot::hold(
        runtime.clone(),
        parent_id.clone(),
        runtime.0.slots.clone().acquire_owned().await.unwrap(),
    )
    .unwrap();
    let mut changes = runtime.changes();
    let waiting = {
        let runtime = runtime.clone();
        let parent_id = parent_id.clone();
        tokio::spawn(async move { runtime.wait_for_child(&parent_id, &child_id).await })
    };
    loop {
        if runtime.task(&parent_id).await.unwrap().state == TaskState::WaitingChild {
            break;
        }
        changes.changed().await.unwrap();
    }
    waiting.abort();
    assert!(waiting.await.unwrap_err().is_cancelled());
    cancelled.changed().await.unwrap();
    assert!(*cancelled.borrow());
    loop {
        if runtime.task(&parent_id).await.unwrap().state == TaskState::Cancelled {
            break;
        }
        changes.changed().await.unwrap();
    }
    drop(slot);
    assert_eq!(runtime.0.slots.available_permits(), runtime.0.capacity);
    drop(runtime);
}

#[tokio::test]
async fn archive_files_finished_work_away_durably_and_refuses_running_work() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let done = fixture(None, TaskState::Completed);
    let running = fixture(None, TaskState::Completed);
    let (done_id, running_id) = (done.id.clone(), running.id.clone());
    let runtime = runtime(root.path(), vec![done, running]).await;

    runtime
        .command(CoordinationCommand::Archive {
            id: done_id.clone(),
        })
        .await
        .unwrap();
    let archived_at = runtime.task(&done_id).await.unwrap().archived_at;
    assert!(archived_at.is_some());
    // Archiving again keeps the original time rather than bumping the revision.
    let revision = runtime.snapshot().await.revision;
    runtime
        .command(CoordinationCommand::Archive {
            id: done_id.clone(),
        })
        .await
        .unwrap();
    assert_eq!(runtime.snapshot().await.revision, revision);
    assert_eq!(
        runtime.task(&done_id).await.unwrap().archived_at,
        archived_at
    );

    // The record survives a restart.
    drop(runtime);
    let path = root.path().join("tasks.json");
    let runtime = CoordinationRuntime::open(path, Arc::new(crate::AppState::new()))
        .await
        .unwrap();
    assert_eq!(
        runtime.task(&done_id).await.unwrap().archived_at,
        archived_at
    );
    runtime
        .command(CoordinationCommand::Unarchive {
            id: done_id.clone(),
        })
        .await
        .unwrap();
    assert!(runtime.task(&done_id).await.unwrap().archived_at.is_none());

    let mut data = runtime.0.data.lock().await;
    data.tasks.get_mut(&running_id).unwrap().state = TaskState::Running;
    drop(data);
    let refused = runtime
        .command(CoordinationCommand::Archive {
            id: running_id.clone(),
        })
        .await;
    assert!(
        matches!(refused, Err(CoordinationError::Conflict(_))),
        "{refused:?}"
    );
    assert!(runtime
        .task(&running_id)
        .await
        .unwrap()
        .archived_at
        .is_none());
    drop(runtime);
}

#[tokio::test]
async fn execution_budget_is_saved_without_starting_and_active_changes_are_refused() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let task = fixture(None, TaskState::Completed);
    let id = task.id.clone();
    let runtime = runtime(root.path(), vec![task]).await;
    runtime
        .command(CoordinationCommand::SetExecutionBudget {
            id: id.clone(),
            seconds: Some(60),
        })
        .await
        .unwrap();
    let saved = runtime.task(&id).await.unwrap();
    assert_eq!(saved.execution_timeout_seconds, Some(60));
    assert_eq!(saved.state, TaskState::Completed);
    assert_eq!(saved.messages.len(), 1);
    let before = std::fs::read(root.path().join("tasks.json")).unwrap();
    for seconds in [Some(0), Some(u64::MAX)] {
        assert!(runtime
            .command(CoordinationCommand::SetExecutionBudget {
                id: id.clone(),
                seconds
            })
            .await
            .is_err());
        assert_eq!(
            std::fs::read(root.path().join("tasks.json")).unwrap(),
            before
        );
    }
    {
        runtime
            .0
            .data
            .lock()
            .await
            .tasks
            .get_mut(&id)
            .unwrap()
            .state = TaskState::Running;
    }
    assert!(runtime
        .command(CoordinationCommand::SetExecutionBudget {
            id: id.clone(),
            seconds: Some(120)
        })
        .await
        .is_err());
    {
        runtime
            .0
            .data
            .lock()
            .await
            .tasks
            .get_mut(&id)
            .unwrap()
            .state = TaskState::Completed;
    }
    drop(runtime);
    let reopened = CoordinationRuntime::open(
        root.path().join("tasks.json"),
        Arc::new(crate::AppState::new()),
    )
    .await
    .unwrap();
    assert_eq!(
        reopened.task(&id).await.unwrap().execution_timeout_seconds,
        Some(60)
    );
    reopened
        .command(CoordinationCommand::SetExecutionBudget {
            id: id.clone(),
            seconds: None,
        })
        .await
        .unwrap();
    assert_eq!(
        reopened.task(&id).await.unwrap().execution_timeout_seconds,
        None
    );
    drop(reopened);
}

#[tokio::test]
async fn a_budget_stops_the_task_tree_preserves_partial_output_and_does_not_become_a_quota_retry() {
    let root = bruhs_os::temp::tempdir().unwrap();
    let parent = fixture(None, TaskState::Completed);
    let parent_id = parent.id.clone();
    let child = fixture(Some(parent_id.clone()), TaskState::Completed);
    let child_id = child.id.clone();
    let other = fixture(None, TaskState::Completed);
    let other_id = other.id.clone();
    let runtime = runtime(root.path(), vec![parent, child, other]).await;
    {
        let mut data = runtime.0.data.lock().await;
        for id in [&parent_id, &child_id] {
            let task = data.tasks.get_mut(id).unwrap();
            task.state = TaskState::Running;
            task.live_output = "Retained partial work".into();
            task.auto_resume_on_limit = true;
            task.resume_at = Some(EpochMs::now());
        }
        drop(data);
    }
    runtime
        .stop_tree(
            &parent_id,
            TaskState::Interrupted,
            Some(crate::agent::execution_budget_message(1)),
        )
        .await
        .unwrap();
    let parent = runtime.task(&parent_id).await.unwrap();
    assert_eq!(parent.state, TaskState::Interrupted);
    assert!(parent.error.unwrap().contains("execution budget"));
    assert_eq!(
        parent.messages.last().unwrap().text,
        "Retained partial work"
    );
    assert!(parent.resume_at.is_none());
    let child = runtime.task(&child_id).await.unwrap();
    assert_eq!(child.state, TaskState::Cancelled);
    assert!(child.resume_at.is_none());
    assert_eq!(
        runtime.task(&other_id).await.unwrap().state,
        TaskState::Completed
    );
    drop(runtime);
}
