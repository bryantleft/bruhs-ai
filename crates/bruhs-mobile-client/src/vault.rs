//! Each record is a single atomic secure-store item. Mutations take &mut self
//! so a shared vault serializes read/modify/write operations.
use crate::{
    host::{Authority, Host},
    ClientResult, Failure, FailureKind,
};
use bruhs_models::{
    mobile::{MobileCommand, REQUEST_BYTES},
    Uuid,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> ClientResult<Option<Vec<u8>>>;
    /// Replace one item atomically, preserving the previous bytes on failure.
    fn set(&self, key: &str, value: &[u8]) -> ClientResult<()>;
    fn remove(&self, key: &str) -> ClientResult<()>;
}
#[derive(Clone, Deserialize, Serialize, Debug, PartialEq, Eq)]
pub struct UncertainTask {
    pub id: Uuid,
    pub description: String,
    pub at: u64,
}
pub type Drafts = BTreeMap<String, String>;
#[derive(Clone, Default, Deserialize, Serialize, Debug, PartialEq, Eq)]
pub struct ThreadWorkspace {
    pub pinned: BTreeSet<String>,
    pub outbox: Vec<QueuedPrompt>,
}

#[derive(Clone, Deserialize, Serialize, Debug, PartialEq, Eq)]
pub struct QueuedPrompt {
    pub id: Uuid,
    pub thread_id: String,
    pub text: String,
    /// A terminal receipt stops delivery but keeps the text available for review.
    pub issue: Option<String>,
}

pub struct Vault<S> {
    store: S,
    development: bool,
}
#[derive(Default, Deserialize, Serialize)]
struct Catalog {
    hosts: Vec<Host>,
    removed: Vec<Uuid>,
    #[serde(default)]
    last_host: Option<Uuid>,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum SavedCatalog {
    Current(Catalog),
    Legacy(Vec<Host>),
}
const HOSTS: &str = "bruhs.rust.hosts";
impl<S: SecretStore> Vault<S> {
    pub fn new(store: S, development: bool) -> Self {
        Self { store, development }
    }
    fn read<R: DeserializeOwned>(&self, key: &str) -> ClientResult<Option<R>> {
        let Some(bytes) = self.store.get(key)? else {
            return Ok(None);
        };
        if bytes.len() > REQUEST_BYTES {
            return Err(storage_error());
        }
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| storage_error())
    }
    fn write(&mut self, key: &str, value: &impl Serialize) -> ClientResult<()> {
        let bytes = serde_json::to_vec(value).map_err(|_| storage_error())?;
        if bytes.len() > REQUEST_BYTES {
            return Err(Failure::new(FailureKind::Storage,"This saved record exceeds the mobile command budget. Shorten the draft or remove unused hosts."));
        }
        self.store.set(key, &bytes)
    }
    fn catalog(&self) -> ClientResult<Catalog> {
        let catalog = match self.read(HOSTS)? {
            Some(SavedCatalog::Current(c)) => c,
            Some(SavedCatalog::Legacy(hosts)) => Catalog {
                hosts,
                ..Catalog::default()
            },
            None => Catalog::default(),
        };
        for host in &catalog.hosts {
            host.validate(self.development)?;
        }
        Ok(catalog)
    }
    pub fn hosts(&self) -> ClientResult<Vec<Host>> {
        Ok(self.catalog()?.hosts)
    }
    pub fn launch_hosts(&self) -> ClientResult<(Vec<Host>, Option<Uuid>)> {
        let catalog = self.catalog()?;
        let last = catalog
            .last_host
            .filter(|id| catalog.hosts.iter().any(|h| h.id == *id))
            .or(match catalog.hosts.as_slice() {
                [only] => Some(only.id),
                _ => None,
            });
        Ok((catalog.hosts, last))
    }
    pub fn remember_host(&mut self, host: &Host) -> ClientResult<()> {
        let mut catalog = self.catalog()?;
        if !catalog.hosts.iter().any(|saved| saved.same_scope(host)) {
            return Err(Failure::new(
                FailureKind::Conflict,
                "This connection has changed.",
            ));
        }
        if catalog.last_host != Some(host.id) {
            catalog.last_host = Some(host.id);
            self.write(HOSTS, &catalog)?;
        }
        Ok(())
    }
    pub fn cleanup_removed(&mut self) -> ClientResult<()> {
        let mut catalog = self.catalog()?;
        if catalog.removed.is_empty() {
            return Ok(());
        }
        for id in &catalog.removed {
            for family in ["pending", "task-pending", "drafts", "workspace"] {
                self.store.remove(&format!("bruhs.rust.{family}.{id}"))?;
            }
        }
        catalog.removed.clear();
        self.write(HOSTS, &catalog)
    }
    pub fn save_host(&mut self, host: &Host) -> ClientResult<()> {
        host.validate(self.development)?;
        self.cleanup_removed()?;
        let mut catalog = self.catalog()?;
        let hosts = &mut catalog.hosts;
        if let Some(existing) = hosts.iter_mut().find(|h| h.id == host.id) {
            if !existing.same_scope(host) {
                return Err(Failure::new(
                    FailureKind::Conflict,
                    "This pairing belongs to a different credential. Pair again.",
                ));
            }
            *existing = host.clone();
        } else {
            hosts.push(host.clone())
        }
        self.write(HOSTS, &catalog)
    }
    pub fn remove_host(&mut self, id: Uuid) -> ClientResult<()> {
        let mut catalog = self.catalog()?;
        catalog.hosts.retain(|h| h.id != id);
        if catalog.last_host == Some(id) {
            catalog.last_host = None;
        }
        if !catalog.removed.contains(&id) {
            catalog.removed.push(id);
        }
        self.write(HOSTS, &catalog)?;
        self.cleanup_removed()
    }
    fn key(&self, host: &Host, authority: Authority, family: &str) -> ClientResult<String> {
        if host.authority != authority {
            return Err(Failure::invalid(match authority {
                Authority::Desktop => "Native commands belong to a desktop pairing.",
                Authority::Tasks => "Task delivery belongs to a durable task connection.",
            }));
        }
        if !self.hosts()?.iter().any(|h| h.same_scope(host)) {
            return Err(Failure::new(
                FailureKind::Conflict,
                "The selected host changed. Read its current state before continuing.",
            ));
        }
        Ok(format!("bruhs.rust.{family}.{}", host.id))
    }
    pub fn pending(&self, host: &Host) -> ClientResult<Option<MobileCommand>> {
        self.read(&self.key(host, Authority::Desktop, "pending")?)
    }
    pub fn save_pending(
        &mut self,
        host: &Host,
        pending: Option<&MobileCommand>,
    ) -> ClientResult<()> {
        let key = self.key(host, Authority::Desktop, "pending")?;
        match pending {
            Some(cmd) => self.write(&key, cmd),
            None => self.store.remove(&key),
        }
    }
    pub fn task_pending(&self, host: &Host) -> ClientResult<Option<UncertainTask>> {
        self.read(&self.key(host, Authority::Tasks, "task-pending")?)
    }
    pub fn save_task_pending(
        &mut self,
        host: &Host,
        pending: Option<&UncertainTask>,
    ) -> ClientResult<()> {
        let key = self.key(host, Authority::Tasks, "task-pending")?;
        match pending {
            Some(op) => self.write(&key, op),
            None => self.store.remove(&key),
        }
    }
    pub fn workspace(&self, host: &Host) -> ClientResult<ThreadWorkspace> {
        Ok(self
            .read(&self.key(host, Authority::Desktop, "workspace")?)?
            .unwrap_or_default())
    }
    pub fn save_workspace(&mut self, host: &Host, workspace: &ThreadWorkspace) -> ClientResult<()> {
        let key = self.key(host, Authority::Desktop, "workspace")?;
        self.write(&key, workspace)
    }
    pub fn drafts(&self, host: &Host) -> ClientResult<Drafts> {
        Ok(self
            .read(&self.key(host, host.authority, "drafts")?)?
            .unwrap_or_default())
    }
    pub fn save_drafts(&mut self, host: &Host, drafts: &Drafts) -> ClientResult<()> {
        let key = self.key(host, host.authority, "drafts")?;
        self.write(&key, drafts)
    }
}
fn storage_error() -> Failure {
    Failure::new(
        FailureKind::Storage,
        "Saved credentials are unreadable. Remove this host and pair again.",
    )
}
