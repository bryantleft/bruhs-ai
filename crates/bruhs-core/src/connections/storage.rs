//! Values live in keychain; atomically replaced metadata never contains tokens.
use super::{ConnectionError as Error, Tokens};
use bruhs_models::connections::{ConnectionState, ServiceProvider};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};
use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};
use zeroize::Zeroizing;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Metadata {
    pub id: String,
    pub account: String,
    #[serde(default)]
    pub account_id: Option<String>,
    pub scopes: Vec<String>,
    pub state: ConnectionState,
    pub registration: String,
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
    #[serde(default)]
    pub refresh_available: bool,
}

/// Where one account's connection lives. The legacy slot keeps the names
/// a single account per provider has always used (`{provider}.json`, keychain
/// account `{provider}`), so existing connections need no migration and no
/// keychain item moves. Every other account gets its own slot named by a
/// hash of its stable subject: `{provider}.{h}.json`, keychain `{provider}:{h}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Slot {
    Legacy,
    Account(String),
}

/// 16 lowercase hex characters of SHA-256 over an account's stable subject.
pub(crate) fn account_key(subject: &str) -> String {
    use sha2::{Digest as _, Sha256};
    let digest = Sha256::digest(subject.as_bytes());
    digest[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn is_account_key(key: &str) -> bool {
    key.len() == 16
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl Slot {
    pub fn for_subject(subject: &str) -> Self {
        Self::Account(account_key(subject))
    }

    /// File stem of the metadata and lock files.
    fn stem(&self, provider: ServiceProvider) -> String {
        match self {
            Self::Legacy => provider.id().to_owned(),
            Self::Account(key) => format!("{}.{key}", provider.id()),
        }
    }

    /// The `bruhs-ai-connections` keychain account holding this slot's tokens.
    pub fn keychain_account(&self, provider: ServiceProvider) -> String {
        match self {
            Self::Legacy => provider.id().to_owned(),
            Self::Account(key) => format!("{}:{key}", provider.id()),
        }
    }

    /// The provider and slot a metadata file name (`{stem}.json`) belongs to.
    pub fn from_file_name(name: &str) -> Option<(ServiceProvider, Self)> {
        let stem = name.strip_suffix(".json")?;
        ServiceProvider::ALL.into_iter().find_map(|provider| {
            let rest = stem.strip_prefix(provider.id())?;
            if rest.is_empty() {
                Some((provider, Self::Legacy))
            } else {
                rest.strip_prefix('.')
                    .filter(|key| is_account_key(key))
                    .map(|key| (provider, Self::Account(key.to_owned())))
            }
        })
    }

    /// Whether `account` is a keychain account some slot uses.
    pub fn is_keychain_account(account: &str) -> bool {
        ServiceProvider::ALL.into_iter().any(|provider| {
            account.strip_prefix(provider.id()).is_some_and(|rest| {
                rest.is_empty() || rest.strip_prefix(':').is_some_and(is_account_key)
            })
        })
    }
}

type Key = (ServiceProvider, Slot);
type Memory = Arc<Mutex<HashMap<Key, (Metadata, Option<Zeroizing<String>>)>>>;

#[derive(Clone)]
pub(super) struct Store {
    memory: Option<Memory>,
    locks: Arc<Mutex<HashMap<Key, Arc<AsyncMutex<()>>>>>,
    #[cfg(test)]
    before_write: Option<Arc<tokio::sync::Notify>>,
}

pub(super) struct Lease {
    store: Store,
    provider: ServiceProvider,
    slot: Slot,
    guard: Arc<LeaseGuard>,
}

struct LeaseGuard {
    _file: Option<File>,
    _lock: OwnedMutexGuard<()>,
}

fn directory() -> Result<PathBuf, Error> {
    Ok(bruhs_os::ProjectDirs::from("dev", "bruhs", "bruhs-ai")
        .ok_or(Error::Storage)?
        .data_local_dir()
        .join("connections"))
}

fn metadata(provider: ServiceProvider, slot: &Slot) -> Result<Option<Metadata>, Error> {
    match fs::read(directory()?.join(format!("{}.json", slot.stem(provider)))) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| Error::Storage),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Error::Storage),
    }
}

fn slots(provider: ServiceProvider) -> Result<Vec<Slot>, Error> {
    let entries = match fs::read_dir(directory()?) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Error::Storage),
    };
    let mut slots = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|_| Error::Storage)?;
        if let Some((owner, slot)) = entry.file_name().to_str().and_then(Slot::from_file_name) {
            if owner == provider {
                slots.push(slot);
            }
        }
    }
    Ok(slots)
}

fn persist(provider: ServiceProvider, slot: &Slot, metadata: &Metadata) -> Result<(), Error> {
    let directory = directory()?;
    let mut file = bruhs_os::temp::NamedTempFile::new_in(&directory).map_err(|_| Error::Storage)?;
    serde_json::to_writer(&mut file, metadata).map_err(|_| Error::Storage)?;
    file.flush()
        .and_then(|()| file.as_file().sync_all())
        .map_err(|_| Error::Storage)?;
    file.persist(directory.join(format!("{}.json", slot.stem(provider))))
        .map_err(|_| Error::Storage)?;
    #[cfg(unix)]
    File::open(&directory)
        .and_then(|file| file.sync_all())
        .map_err(|_| Error::Storage)?;
    Ok(())
}

fn keychain(provider: ServiceProvider, slot: &Slot) -> Result<keyring::Entry, Error> {
    keyring::Entry::new("bruhs-ai-connections", &slot.keychain_account(provider))
        .map_err(|_| Error::Storage)
}

impl Store {
    pub fn os() -> Self {
        Self {
            memory: None,
            locks: Arc::default(),
            #[cfg(test)]
            before_write: None,
        }
    }
    pub fn memory() -> Self {
        Self {
            memory: Some(Arc::default()),
            locks: Arc::default(),
            #[cfg(test)]
            before_write: None,
        }
    }

    #[cfg(test)]
    pub(super) fn metadata_only(&self, provider: ServiceProvider, metadata: Metadata) {
        self.metadata_only_in(provider, Slot::Legacy, metadata);
    }

    #[cfg(test)]
    pub(super) fn metadata_only_in(
        &self,
        provider: ServiceProvider,
        slot: Slot,
        metadata: Metadata,
    ) {
        self.memory
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .insert((provider, slot), (metadata, None));
    }

    /// Every slot of `provider` with saved metadata (tombstones included),
    /// the legacy slot first, then accounts in a stable order.
    pub async fn slots(&self, provider: ServiceProvider) -> Result<Vec<Slot>, Error> {
        let memory = self.memory.clone();
        let mut slots = tokio::task::spawn_blocking(move || match memory {
            Some(memory) => Ok(memory
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .keys()
                .filter(|(owner, _)| *owner == provider)
                .map(|(_, slot)| slot.clone())
                .collect()),
            None => slots(provider),
        })
        .await
        .map_err(|_| Error::Storage)??;
        slots.sort();
        slots.dedup();
        Ok(slots)
    }

    pub async fn metadata(
        &self,
        provider: ServiceProvider,
        slot: &Slot,
    ) -> Result<Option<Metadata>, Error> {
        let memory = self.memory.clone();
        let slot = slot.clone();
        tokio::task::spawn_blocking(move || match memory {
            Some(memory) => Ok(memory
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&(provider, slot))
                .map(|(m, _)| m.clone())),
            None => metadata(provider, &slot),
        })
        .await
        .map_err(|_| Error::Storage)?
    }

    /// Every saved slot of `provider` with its metadata, tombstones included.
    pub async fn saved(&self, provider: ServiceProvider) -> Result<Vec<(Slot, Metadata)>, Error> {
        let mut saved = Vec::new();
        for slot in self.slots(provider).await? {
            if let Some(metadata) = self.metadata(provider, &slot).await? {
                saved.push((slot, metadata));
            }
        }
        Ok(saved)
    }

    pub async fn lease(&self, provider: ServiceProvider, slot: Slot) -> Result<Lease, Error> {
        let lock = self
            .locks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((provider, slot.clone()))
            .or_default()
            .clone();
        let lock = lock.lock_owned().await;
        let file = if self.memory.is_none() {
            let stem = slot.stem(provider);
            Some(
                tokio::task::spawn_blocking(move || {
                    let directory = directory()?;
                    fs::create_dir_all(&directory).map_err(|_| Error::Storage)?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt as _;
                        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                            .map_err(|_| Error::Storage)?;
                    }
                    let mut options = OpenOptions::new();
                    options.create(true).truncate(false).read(true).write(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt as _;
                        options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
                    }
                    let file = options
                        .open(directory.join(format!("{stem}.lock")))
                        .map_err(|_| Error::Storage)?;
                    file.lock().map_err(|_| Error::Storage)?;
                    Ok::<_, Error>(file)
                })
                .await
                .map_err(|_| Error::Storage)??,
            )
        } else {
            None
        };
        Ok(Lease {
            store: self.clone(),
            provider,
            slot,
            guard: Arc::new(LeaseGuard {
                _file: file,
                _lock: lock,
            }),
        })
    }
}

impl Lease {
    pub async fn metadata(&self) -> Result<Option<Metadata>, Error> {
        self.store.metadata(self.provider, &self.slot).await
    }

    pub async fn read(&self) -> Result<Option<Tokens>, Error> {
        let snapshot = self.metadata().await?;
        if snapshot
            .as_ref()
            .is_some_and(|m| m.state == ConnectionState::Disconnected)
        {
            return Ok(None);
        }
        let memory = self.store.memory.clone();
        let provider = self.provider;
        let slot = self.slot.clone();
        let guard = self.guard.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            let payload = if let Some(memory) = memory {
                memory
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get(&(provider, slot))
                    .and_then(|(_, value)| value.clone())
            } else {
                if metadata(provider, &slot)?.is_none() {
                    return Ok(None);
                }
                match keychain(provider, &slot)?.get_password() {
                    Ok(value) => Some(Zeroizing::new(value)),
                    Err(keyring::Error::NoEntry) => None,
                    Err(_) => return Err(Error::Storage),
                }
            };
            let tokens: Option<Tokens> = payload
                .map(|value| serde_json::from_str(&value).map_err(|_| Error::Storage))
                .transpose()?;
            Ok(tokens.filter(|tokens| snapshot.as_ref().is_some_and(|m| m.id == tokens.id)))
        })
        .await
        .map_err(|_| Error::Storage)?
    }

    pub async fn write(&self, tokens: &Tokens) -> Result<(), Error> {
        let memory = self.store.memory.clone();
        let provider = self.provider;
        let slot = self.slot.clone();
        let value = Zeroizing::new(serde_json::to_string(tokens).map_err(|_| Error::Storage)?);
        let mut data = Metadata {
            id: tokens.id.clone(),
            account: tokens.account.clone(),
            account_id: Some(tokens.account_id.clone()),
            scopes: tokens.scopes.clone(),
            state: ConnectionState::Unavailable,
            registration: tokens.registration.clone(),
            expires_at_ms: tokens.expires_at_ms,
            refresh_available: tokens.refresh_token.is_some(),
        };
        let guard = self.guard.clone();
        #[cfg(test)]
        let before_write = self.store.before_write.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            #[cfg(test)]
            if let Some(started) = before_write {
                started.notify_one();
            }
            if let Some(memory) = memory {
                data.state = ConnectionState::Connected;
                memory
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert((provider, slot), (data, Some(value)));
            } else {
                persist(provider, &slot, &data)?;
                keychain(provider, &slot)?
                    .set_password(&value)
                    .map_err(|_| Error::Storage)?;
                data.state = ConnectionState::Connected;
                persist(provider, &slot, &data)?;
            }
            Ok(())
        })
        .await
        .map_err(|_| Error::Storage)?
    }

    pub async fn needs_sign_in(&self) -> Result<(), Error> {
        let memory = self.store.memory.clone();
        let provider = self.provider;
        let slot = self.slot.clone();
        let guard = self.guard.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            if let Some(memory) = memory {
                if let Some((metadata, _)) = memory
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_mut(&(provider, slot))
                {
                    metadata.state = ConnectionState::NeedsSignIn;
                }
            } else if let Some(mut data) = metadata(provider, &slot)? {
                data.state = ConnectionState::NeedsSignIn;
                persist(provider, &slot, &data)?;
            }
            Ok(())
        })
        .await
        .map_err(|_| Error::Storage)?
    }

    /// The provider refused this account's credentials for good (a revoked
    /// or expired grant): it keeps its identity and asks for sign-in, and
    /// its tokens are deleted, so a later sign-in can't reuse them.
    pub async fn revoked(&self) -> Result<(), Error> {
        let memory = self.store.memory.clone();
        let provider = self.provider;
        let slot = self.slot.clone();
        let guard = self.guard.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            if let Some(memory) = memory {
                if let Some((metadata, value)) = memory
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .get_mut(&(provider, slot))
                {
                    metadata.state = ConnectionState::NeedsSignIn;
                    metadata.refresh_available = false;
                    *value = None;
                }
                return Ok(());
            }
            if let Some(mut data) = metadata(provider, &slot)? {
                data.state = ConnectionState::NeedsSignIn;
                data.refresh_available = false;
                persist(provider, &slot, &data)?;
            }
            match keychain(provider, &slot)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(Error::Storage),
            }
        })
        .await
        .map_err(|_| Error::Storage)?
    }

    pub async fn clear(&self) -> Result<(), Error> {
        let memory = self.store.memory.clone();
        let provider = self.provider;
        let slot = self.slot.clone();
        let guard = self.guard.clone();
        tokio::task::spawn_blocking(move || {
            let _guard = guard;
            // Keep a durable generation fence even if no account was connected.
            let tombstone = Metadata {
                id: bruhs_models::Uuid::new_v4().to_string(),
                account: String::new(),
                account_id: None,
                scopes: Vec::new(),
                state: ConnectionState::Disconnected,
                registration: String::new(),
                expires_at_ms: None,
                refresh_available: false,
            };
            if let Some(memory) = memory {
                memory
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert((provider, slot), (tombstone, None));
            } else {
                persist(provider, &slot, &tombstone)?;
                match keychain(provider, &slot)?.delete_credential() {
                    Ok(()) | Err(keyring::Error::NoEntry) => {}
                    Err(_) => {
                        let mut failed = tombstone;
                        failed.state = ConnectionState::Unavailable;
                        persist(provider, &slot, &failed)?;
                        return Err(Error::Storage);
                    }
                }
            }
            Ok(())
        })
        .await
        .map_err(|_| Error::Storage)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn aborting_a_write_keeps_the_lease_until_blocking_io_finishes() {
        let started = Arc::new(tokio::sync::Notify::new());
        let mut store = Store::memory();
        store.before_write = Some(started.clone());
        let lease = store
            .lease(ServiceProvider::Google, Slot::Legacy)
            .await
            .unwrap();
        let memory = store.memory.clone().unwrap();
        let (held_tx, held_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let gate = std::thread::spawn(move || {
            let _blocked = memory.lock().unwrap();
            held_tx.send(()).unwrap();
            release_rx.recv().unwrap();
        });
        held_rx.recv().unwrap();
        let task = tokio::spawn(async move {
            let tokens = Tokens {
                id: "id".into(),
                access_token: "private".into(),
                refresh_token: None,
                expires_at_ms: None,
                account_id: "subject".into(),
                account: "user".into(),
                scopes: vec![],
                registration: "registration".into(),
            };
            lease.write(&tokens).await
        });
        started.notified().await;
        task.abort();
        let _ = task.await;
        assert!(tokio::time::timeout(
            std::time::Duration::from_millis(20),
            store.lease(ServiceProvider::Google, Slot::Legacy)
        )
        .await
        .is_err());
        release_tx.send(()).unwrap();
        gate.join().unwrap();
        let lease = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            store.lease(ServiceProvider::Google, Slot::Legacy),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(lease.read().await.unwrap().unwrap().access_token, "private");
        drop(lease);
    }

    #[tokio::test]
    async fn a_failed_disconnect_tombstone_cannot_reveal_the_old_bundle() {
        let store = Store::memory();
        let provider = ServiceProvider::Google;
        let lease = store.lease(provider, Slot::Legacy).await.unwrap();
        let tokens = Tokens {
            id: "old".into(),
            access_token: "private".into(),
            refresh_token: None,
            expires_at_ms: None,
            account_id: "subject".into(),
            account: "user".into(),
            scopes: vec![],
            registration: "registration".into(),
        };
        lease.write(&tokens).await.unwrap();
        let memory = store.memory.as_ref().unwrap();
        {
            let mut memory = memory.lock().unwrap();
            let (metadata, _) = memory.get_mut(&(provider, Slot::Legacy)).unwrap();
            metadata.id = "disconnect-fence".into();
            metadata.state = ConnectionState::Unavailable;
            drop(memory);
        }
        assert!(lease.read().await.unwrap().is_none());
        drop(lease);
    }
}
