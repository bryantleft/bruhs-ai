//! Google Calendar accounts. The first account keeps the names a single
//! account has always used: keychain `bruhs-ai` / `google-calendar` and the
//! state files at the root of `calendar/google`. That is the legacy slot,
//! so an existing connection needs no migration and no keychain item moves.
//!
//! Every further account is named by 16 hex characters of SHA-256 over its
//! Google subject (the same naming as service connections): keychain
//! `google-calendar:{h}` and state under `calendar/google/accounts/{h}/`.
//! The registry `calendar/google/accounts.json` lists those accounts with
//! their subject and address; a missing registry means the legacy slot is
//! the only one.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use bruhs_models::LEGACY_GOOGLE_ACCOUNT;

/// The keychain account of the legacy slot, under service `bruhs-ai`.
pub const LEGACY_KEYCHAIN_ACCOUNT: &str = "google-calendar";
/// The registry of further accounts, at the root of the state directory.
pub const ACCOUNTS_FILENAME: &str = "accounts.json";
/// The folder holding each further account's state directory.
pub const ACCOUNTS_DIR: &str = "accounts";

/// Where one Google Calendar account's tokens and state live.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AccountSlot {
    Legacy,
    /// 16 lowercase hex characters naming the account.
    Account(String),
}

impl AccountSlot {
    /// The slot of the account with Google subject `subject`, when it is
    /// not the legacy one.
    pub fn for_subject(subject: &str) -> Self {
        Self::Account(crate::connections::account_key(subject))
    }

    /// The slot an account id (as the API and the wire name it) refers to:
    /// [`LEGACY_GOOGLE_ACCOUNT`] or 16 lowercase hex characters.
    pub fn from_id(id: &str) -> Option<Self> {
        if id == LEGACY_GOOGLE_ACCOUNT {
            Some(Self::Legacy)
        } else if crate::connections::is_account_key(id) {
            Some(Self::Account(id.to_owned()))
        } else {
            None
        }
    }

    /// The account id the API and the sync stream use.
    pub fn id(&self) -> &str {
        match self {
            Self::Legacy => LEGACY_GOOGLE_ACCOUNT,
            Self::Account(key) => key,
        }
    }

    /// The keychain account (service `bruhs-ai`) holding this slot's tokens.
    pub fn keychain_account(&self) -> String {
        match self {
            Self::Legacy => LEGACY_KEYCHAIN_ACCOUNT.to_owned(),
            Self::Account(key) => format!("{LEGACY_KEYCHAIN_ACCOUNT}:{key}"),
        }
    }

    /// Whether `account` is a keychain account some slot uses.
    pub fn is_keychain_account(account: &str) -> bool {
        account
            .strip_prefix(LEGACY_KEYCHAIN_ACCOUNT)
            .is_some_and(|rest| {
                rest.is_empty()
                    || rest
                        .strip_prefix(':')
                        .is_some_and(crate::connections::is_account_key)
            })
    }

    /// This slot's state directory under the calendar state root.
    pub fn dir(&self, root: &Path) -> PathBuf {
        match self {
            Self::Legacy => root.to_path_buf(),
            Self::Account(key) => root.join(ACCOUNTS_DIR).join(key),
        }
    }
}

/// One further account in the registry. Never holds a token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountRecord {
    /// 16 lowercase hex characters: the slot's name.
    pub key: String,
    /// Google's stable id for the account.
    pub subject: String,
    /// The address Google reported when it last signed in.
    #[serde(default)]
    pub email: Option<String>,
}

impl AccountRecord {
    pub fn slot(&self) -> AccountSlot {
        AccountSlot::Account(self.key.clone())
    }
}

/// The keychain accounts (service `bruhs-ai`) the registry under `root`
/// names, for backups: `google-calendar:{h}` for each row whose key is
/// well formed. A missing registry names none.
///
/// # Errors
///
/// The registry exists but cannot be read or parsed.
pub fn registry_keychain_accounts(root: &Path) -> std::io::Result<Vec<String>> {
    let path = root.join(ACCOUNTS_FILENAME);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let records: Vec<AccountRecord> = serde_json::from_slice(&bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    Ok(records
        .iter()
        .filter_map(|record| AccountSlot::from_id(&record.key))
        .filter(|slot| *slot != AccountSlot::Legacy)
        .map(|slot| slot.keychain_account())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_name_their_keychain_accounts_and_directories() {
        let root = Path::new("/state");
        assert_eq!(AccountSlot::Legacy.keychain_account(), "google-calendar");
        assert_eq!(AccountSlot::Legacy.dir(root), root);
        let slot = AccountSlot::for_subject("1234567890");
        let AccountSlot::Account(key) = &slot else {
            panic!("{slot:?}");
        };
        assert_eq!(key.len(), 16);
        assert_eq!(slot.keychain_account(), format!("google-calendar:{key}"));
        assert_eq!(slot.dir(root), root.join("accounts").join(key));
        assert_eq!(AccountSlot::from_id(slot.id()), Some(slot.clone()));
        assert_eq!(AccountSlot::from_id("default"), Some(AccountSlot::Legacy));
        assert_eq!(AccountSlot::from_id("../x"), None);
        assert_eq!(AccountSlot::from_id("0123456789ABCDEF"), None);
    }

    #[test]
    fn keychain_accounts_are_recognized() {
        assert!(AccountSlot::is_keychain_account("google-calendar"));
        assert!(AccountSlot::is_keychain_account(
            "google-calendar:0123456789abcdef"
        ));
        assert!(!AccountSlot::is_keychain_account("google-calendar:"));
        assert!(!AccountSlot::is_keychain_account("google-calendar:xyz"));
        assert!(!AccountSlot::is_keychain_account("google-calendarx"));
        assert!(!AccountSlot::is_keychain_account("gmail"));
    }

    #[test]
    fn the_registry_names_its_keychain_accounts() {
        let tmp = bruhs_os::temp::tempdir().unwrap();
        assert!(registry_keychain_accounts(tmp.path()).unwrap().is_empty());
        std::fs::write(
            tmp.path().join(ACCOUNTS_FILENAME),
            r#"[{"key":"0123456789abcdef","subject":"s","email":null},{"key":"bad","subject":"t"}]"#,
        )
        .unwrap();
        assert_eq!(
            registry_keychain_accounts(tmp.path()).unwrap(),
            vec!["google-calendar:0123456789abcdef".to_owned()]
        );
        std::fs::write(tmp.path().join(ACCOUNTS_FILENAME), b"nope").unwrap();
        assert!(registry_keychain_accounts(tmp.path()).is_err());
    }
}
