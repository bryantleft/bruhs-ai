use bruhs_mobile_client::{
    host::{Authority, Host},
    vault::*,
    ClientResult, Failure, FailureKind,
};
use bruhs_models::{mobile::*, Uuid};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

#[derive(Default, Clone)]
struct Memory {
    items: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    fail: Arc<AtomicBool>,
    fail_remove: Arc<AtomicBool>,
}
impl SecretStore for Memory {
    fn get(&self, key: &str) -> ClientResult<Option<Vec<u8>>> {
        Ok(self
            .items
            .lock()
            .expect("test store lock")
            .get(key)
            .cloned())
    }
    fn set(&self, key: &str, bytes: &[u8]) -> ClientResult<()> {
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(Failure::new(FailureKind::Storage, "device locked"));
        }
        self.items
            .lock()
            .expect("test store lock")
            .insert(key.into(), bytes.into());
        Ok(())
    }
    fn remove(&self, key: &str) -> ClientResult<()> {
        if self.fail_remove.swap(false, Ordering::SeqCst) {
            return Err(Failure::new(FailureKind::Storage, "device locked"));
        }
        self.items.lock().expect("test store lock").remove(key);
        Ok(())
    }
}
fn host(authority: Authority) -> Host {
    Host {
        authority,
        id: Uuid::new_v4(),
        origin: "https://pc.test".into(),
        name: "Computer".into(),
        token: "device".into(),
        expires_at_ms: None,
    }
}
#[test]
fn reservation_and_drafts_survive_restart_and_failed_replacements() {
    let store = Memory::default();
    let mut vault = Vault::new(store.clone(), false);
    let desktop = host(Authority::Desktop);
    let tasks = host(Authority::Tasks);
    vault.save_host(&desktop).unwrap();
    vault.save_host(&tasks).unwrap();
    let cmd = MobileCommand {
        id: Uuid::new_v4(),
        sequence: 5,
        action: MobileAction::Prompt {
            thread_id: "thread".into(),
            text: "🍎".repeat(3000),
        },
    };
    let drafts = Drafts::from([("thread".into(), "unsent changes".into())]);
    vault.save_drafts(&desktop, &drafts).unwrap();
    vault.save_pending(&desktop, Some(&cmd)).unwrap();
    store.fail.store(true, Ordering::SeqCst);
    let mut next = cmd.clone();
    next.sequence += 1;
    assert!(vault.save_pending(&desktop, Some(&next)).is_err());
    let mut vault = Vault::new(store.clone(), false);
    assert_eq!(vault.pending(&desktop).unwrap(), Some(cmd.clone()));
    assert_eq!(vault.drafts(&desktop).unwrap(), drafts);
    next.action = MobileAction::Prompt {
        thread_id: "thread".into(),
        text: "x".repeat(REQUEST_BYTES),
    };
    assert!(vault.save_pending(&desktop, Some(&next)).is_err());
    assert_eq!(vault.pending(&desktop).unwrap(), Some(cmd));
    let marker = UncertainTask {
        id: Uuid::new_v4(),
        description: "proposal".into(),
        at: 1,
    };
    vault.save_task_pending(&tasks, Some(&marker)).unwrap();
    assert!(vault.save_task_pending(&desktop, Some(&marker)).is_err());
    assert!(vault.pending(&tasks).is_err());
    assert!(vault.drafts(&tasks).unwrap().is_empty());
    assert!(vault
        .save_host(&Host {
            token: "different".into(),
            ..desktop.clone()
        })
        .is_err());
    vault.remove_host(desktop.id).unwrap();
    assert_eq!(vault.hosts().unwrap(), vec![tasks.clone()]);
    assert!(vault.pending(&desktop).is_err());
    assert_eq!(vault.task_pending(&tasks).unwrap(), Some(marker));
    assert!(store
        .items
        .lock()
        .unwrap()
        .keys()
        .all(|k| !k.contains(&desktop.id.to_string())));
}
#[test]
fn damaged_secure_record_cannot_be_used() {
    let store = Memory::default();
    let mut vault = Vault::new(store.clone(), false);
    let desktop = host(Authority::Desktop);
    vault.save_host(&desktop).unwrap();
    store
        .set(&format!("bruhs.rust.pending.{}", desktop.id), b"incomplete")
        .unwrap();
    assert_eq!(
        vault.pending(&desktop).unwrap_err().kind,
        FailureKind::Storage
    );
}

#[test]
fn interrupted_forget_invalidates_authority_before_removing_private_records() {
    let store = Memory::default();
    let desktop = host(Authority::Desktop);
    let mut vault = Vault::new(store.clone(), false);
    vault.save_host(&desktop).unwrap();
    vault
        .save_drafts(
            &desktop,
            &Drafts::from([("thread".into(), "private".into())]),
        )
        .unwrap();
    store.fail_remove.store(true, Ordering::SeqCst);
    assert!(vault.remove_host(desktop.id).is_err());
    let mut reopened = Vault::new(store.clone(), false);
    assert!(reopened.hosts().unwrap().is_empty());
    assert!(reopened.drafts(&desktop).is_err());
    reopened.cleanup_removed().unwrap();
    assert_eq!(store.items.lock().expect("test store lock").len(), 1);
    reopened.save_host(&desktop).unwrap();
    assert!(reopened.drafts(&desktop).unwrap().is_empty());
}

#[test]
fn startup_restores_the_chosen_host_and_migrates_old_catalogs() {
    let store = Memory::default();
    let desktop = host(Authority::Desktop);
    let tasks = host(Authority::Tasks);
    store
        .set(
            "bruhs.rust.hosts",
            &serde_json::to_vec(&vec![desktop.clone()]).unwrap(),
        )
        .unwrap();
    let mut vault = Vault::new(store.clone(), false);
    assert_eq!(vault.launch_hosts().unwrap().1, Some(desktop.id));
    vault.save_host(&tasks).unwrap();
    assert_eq!(vault.launch_hosts().unwrap().1, None);
    vault.remember_host(&tasks).unwrap();
    let mut reopened = Vault::new(store, false);
    assert_eq!(reopened.launch_hosts().unwrap().1, Some(tasks.id));
    reopened.remove_host(tasks.id).unwrap();
    assert_eq!(reopened.launch_hosts().unwrap().1, Some(desktop.id));
    reopened.remove_host(desktop.id).unwrap();
    assert_eq!(reopened.launch_hosts().unwrap(), (vec![], None));
}

#[test]
fn workspace_survives_restart_isolates_pairings_and_is_erased_on_forget() {
    let store = Memory::default();
    let mut vault = Vault::new(store.clone(), false);
    let first = host(Authority::Desktop);
    let other = host(Authority::Desktop);
    vault.save_host(&first).unwrap();
    vault.save_host(&other).unwrap();
    let workspace = ThreadWorkspace {
        pinned: ["a".to_owned()].into(),
        outbox: vec![QueuedPrompt {
            id: Uuid::new_v4(),
            thread_id: "a".into(),
            text: "Reply after reconnect".into(),
            issue: None,
        }],
    };
    vault.save_workspace(&first, &workspace).unwrap();
    let mut vault = Vault::new(store.clone(), false);
    assert_eq!(vault.workspace(&first).unwrap(), workspace);
    assert_eq!(vault.workspace(&other).unwrap(), ThreadWorkspace::default());
    store.fail.store(true, Ordering::SeqCst);
    assert!(vault
        .save_workspace(&first, &ThreadWorkspace::default())
        .is_err());
    assert_eq!(vault.workspace(&first).unwrap(), workspace);
    vault.remove_host(first.id).unwrap();
    vault.save_host(&first).unwrap();
    assert_eq!(vault.workspace(&first).unwrap(), ThreadWorkspace::default());
}
