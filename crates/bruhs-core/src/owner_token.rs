//! The companion server's per-launch owner token (BNLE-91). At every launch
//! bruhs-server writes 32 random bytes (hex) to an owner-only file. Its
//! owner-only routes take a request only when it carries that token in the
//! [`HEADER`] header: the desktop's native client reads the file, and the
//! server's own page that calls those routes gets the token inside the page,
//! which another loopback page can't read (the server answers no CORS and
//! that page can be framed only by the server's own pages).
//!
//! The file sits in `<local data dir>/owner/server-<port>` (one per port, so
//! servers of other checkouts don't overwrite each other's), or at
//! `BRUHS_SERVER_TOKEN_FILE`. Bruh runs are kept out of the folder
//! (`secrets::private`), and backups leave it out.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The request header that carries the token.
pub const HEADER: &str = "x-bruhs-owner";
/// The query parameter that carries it on the one route a page opens as an
/// `EventSource`, which can't send headers.
pub const QUERY: &str = "owner";
/// Overrides the token file for the server and every client.
pub const FILE_ENV: &str = "BRUHS_SERVER_TOKEN_FILE";
/// The folder under the local data directory that holds the token files.
pub const DIR: &str = "owner";
/// 32 random bytes, hex encoded.
const HEX_LEN: usize = 64;

/// One launch's token. `Debug` never prints it.
#[derive(Clone, PartialEq, Eq)]
pub struct OwnerToken(Arc<str>);

impl std::fmt::Debug for OwnerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OwnerToken(..)")
    }
}

impl OwnerToken {
    /// 32 bytes from the operating system's CSPRNG, hex encoded.
    #[must_use]
    pub fn generate() -> Self {
        let bytes: [u8; 32] = bruhs_random::array();
        let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        Self(hex.into())
    }

    /// The token as a file holds it, if `contents` has its shape (64
    /// lowercase hex digits, surrounding whitespace ignored).
    #[must_use]
    pub fn parse(contents: &str) -> Option<Self> {
        let token = contents.trim();
        (token.len() == HEX_LEN
            && token
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        .then(|| Self(token.into()))
    }

    /// The token text, for the header and the server's own page.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Constant-time comparison against a presented credential.
    #[must_use]
    pub fn matches(&self, presented: &[u8]) -> bool {
        let expected = self.0.as_bytes();
        if presented.len() != expected.len() {
            return false;
        }
        let difference = expected
            .iter()
            .zip(presented)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        std::hint::black_box(difference) == 0
    }

    /// Write the token for clients, replacing the file atomically, owner
    /// only (0600). The default folder is created or tightened to 0700; a
    /// `BRUHS_SERVER_TOKEN_FILE` folder that exists keeps its mode, and
    /// missing ones are created 0700.
    ///
    /// # Errors
    ///
    /// The folder or the file can't be written.
    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        create_private_dir_all(parent)?;
        if parent.file_name().is_some_and(|name| name == DIR) {
            restrict_dir(parent)?;
        }
        // NamedTempFile is created 0600 on unix and keeps that mode on rename.
        let mut temporary = bruhs_os::temp::NamedTempFile::new_in(parent)?;
        std::io::Write::write_all(&mut temporary, self.0.as_bytes())?;
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|error| error.error)?;
        Ok(())
    }
}

/// Where the server on `port` writes its token: `BRUHS_SERVER_TOKEN_FILE`,
/// else `<local data dir>/owner/server-<port>`.
#[must_use]
pub fn token_file(port: u16) -> Option<PathBuf> {
    std::env::var_os(FILE_ENV)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| default_dir().map(|dir| dir.join(format!("server-{port}"))))
}

/// The token file for the server at `base` (`http://127.0.0.1:3001`), when
/// `base` is a loopback HTTP address with a port: the token is never sent
/// anywhere else.
#[must_use]
pub fn token_file_for_base(base: &str) -> Option<PathBuf> {
    let url = reqwest::Url::parse(base).ok()?;
    (url.scheme() == "http" && is_loopback_name(url.host_str()?))
        .then(|| url.port())
        .flatten()
        .and_then(token_file)
}

/// `<local data dir>/owner`, the folder bruh runs never read.
#[must_use]
pub fn default_dir() -> Option<PathBuf> {
    bruhs_os::ProjectDirs::from("dev", "bruhs", "bruhs-ai")
        .map(|dirs| dirs.data_local_dir().join(DIR))
}

/// The token the running server wrote at `path`, read again on every call
/// because a restarted server writes a new one. `None` when the file is
/// missing or malformed (owner routes then refuse).
#[must_use]
pub fn read(path: &Path) -> Option<OwnerToken> {
    match std::fs::read_to_string(path) {
        Ok(contents) => {
            let token = OwnerToken::parse(&contents);
            if token.is_none() {
                tracing::warn!("the server's owner token file is malformed");
            }
            token
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            tracing::warn!("the server's owner token is unreadable: {error}");
            None
        }
    }
}

/// The loopback names the server answers to.
#[must_use]
pub fn is_loopback_name(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || matches!(host, "127.0.0.1" | "[::1]")
}

fn create_private_dir_all(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)
}

fn restrict_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_hex_that_parse_back_and_never_print() {
        let first = OwnerToken::generate();
        let second = OwnerToken::generate();
        assert_ne!(first, second);
        assert_eq!(OwnerToken::parse(first.as_str()), Some(first.clone()));
        assert_eq!(
            OwnerToken::parse(&format!("{}\n", first.as_str())),
            Some(first.clone())
        );
        assert!(!format!("{first:?}").contains(first.as_str()));
        for bad in [
            String::new(),
            first.as_str()[1..].to_string(),
            format!("{}0", first.as_str()),
            first.as_str().to_uppercase(),
            format!("Bearer {}", first.as_str()),
        ] {
            assert_eq!(OwnerToken::parse(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn comparison_requires_the_exact_token() {
        let token = OwnerToken::generate();
        assert!(token.matches(token.as_str().as_bytes()));
        let mut wrong = token.as_str().as_bytes().to_vec();
        wrong[63] ^= 1;
        assert!(!token.matches(&wrong));
        assert!(!token.matches(&wrong[..63]));
        assert!(!token.matches(b""));
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_owner_only_replaced_and_read_back() {
        use std::os::unix::fs::PermissionsExt;
        let root = bruhs_os::temp::tempdir().unwrap();
        let dir = root.path().join(DIR);
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = dir.join("server-3001");
        let first = OwnerToken::generate();
        first.write_to(&path).unwrap();
        let second = OwnerToken::generate();
        second.write_to(&path).unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&path), mode(&dir)), (0o600, 0o700));
        assert_eq!(read(&path), Some(second));
        assert_eq!(read(&dir.join("missing")), None);
        std::fs::write(&path, "not a token").unwrap();
        assert_eq!(read(&path), None);
    }

    #[test]
    fn only_a_loopback_http_base_with_a_port_gets_a_token_file() {
        for base in [
            "http://127.0.0.1:3001",
            "http://localhost:3001/",
            "http://[::1]:4001",
        ] {
            assert!(
                token_file_for_base(base).is_some() || default_dir().is_none(),
                "{base}"
            );
        }
        for base in [
            "https://127.0.0.1:3001",
            "http://example.com:3001",
            "http://127.0.0.2:3001",
            "http://bruhs.localhost:3001",
            "http://127.0.0.1",
            "not a url",
        ] {
            assert_eq!(token_file_for_base(base), None, "{base}");
        }
    }
}
