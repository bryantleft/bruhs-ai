//! Temporary files and directories that clean up after themselves.
//!
//! This replaces the `tempfile` crate (3.27) with the same API shape and
//! semantics for everything the apps use:
//!
//! - Names are `prefix` + random `[A-Za-z0-9]` characters + `suffix`
//!   (defaults `.tmp`, 6 characters, no suffix) in [`std::env::temp_dir`]
//!   or a given folder; a relative folder is resolved against the current
//!   directory first.
//! - Creation is exclusive (`O_CREAT | O_EXCL`, `CREATE_NEW`) and retried on
//!   a name collision, up to 65536 times, then fails with `AlreadyExists`
//!   ("too many temporary files exist").
//! - Files are created `0600` on Unix; on Windows with
//!   `FILE_ATTRIBUTE_TEMPORARY`, cleared again when a file is kept or
//!   persisted.
//! - [`TempDir`] removes its tree on drop and [`TempPath`] (inside
//!   [`NamedTempFile`]) its file, ignoring errors; [`TempDir::close`] and
//!   [`TempPath::close`] report them.
//! - [`NamedTempFile::persist`] is an atomic `rename` (replacing the
//!   target); [`NamedTempFile::persist_noclobber`] refuses an existing target
//!   (`renameat2`/`renamex_np` with no-replace, falling back to
//!   `link` + `unlink`, or `MoveFileExW` without replace). On failure the
//!   error hands the file back, still temporary.
//! - [`tempfile()`] returns a file with no name: `O_TMPFILE` on Linux where
//!   supported, otherwise created and unlinked at once (Unix), or opened
//!   unshared with delete-on-close (Windows).
//! - Errors from creating, closing, reading or writing say which path they
//!   concern (`… at path "…"`), keeping the underlying error kind.
//!
//! Two deliberate improvements, which no caller depends on:
//!
//! - Random name characters come from the operating system's secure
//!   generator (`bruhs-random`), where `tempfile` used a fast non-secure
//!   generator, so names cannot be predicted from earlier ones.
//! - Directories are created `0700` on Unix. `tempfile` used the process
//!   umask (usually `0755`, readable by other local users).
//!
//! `bench/native-parity` compares names, permissions, exclusivity, persist
//! and cleanup with `tempfile` 3.27.0.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::mem;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::{error, fmt};

const DEFAULT_PREFIX: &str = ".tmp";
const DEFAULT_RANDOM_LEN: usize = 6;
const RETRIES: u32 = 65_536;
const ALPHANUMERIC: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// A new empty directory in [`std::env::temp_dir`], removed with its
/// contents when dropped.
///
/// # Errors
///
/// When the directory cannot be created.
pub fn tempdir() -> io::Result<TempDir> {
    TempDir::new()
}

/// A new empty directory in `dir`, removed with its contents when dropped.
///
/// # Errors
///
/// When the directory cannot be created.
pub fn tempdir_in<P: AsRef<Path>>(dir: P) -> io::Result<TempDir> {
    TempDir::new_in(dir)
}

/// A new file with no name in [`std::env::temp_dir`], gone when closed.
///
/// # Errors
///
/// When the file cannot be created.
pub fn tempfile() -> io::Result<File> {
    tempfile_in(std::env::temp_dir())
}

/// A new file with no name in `dir`, gone when closed.
///
/// # Errors
///
/// When the file cannot be created.
pub fn tempfile_in<P: AsRef<Path>>(dir: P) -> io::Result<File> {
    imp::create_unnamed(dir.as_ref())
}

/// Options for a temporary file or directory's name.
#[derive(Debug, Clone)]
pub struct Builder {
    prefix: OsString,
    suffix: OsString,
    random_len: usize,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            prefix: OsString::from(DEFAULT_PREFIX),
            suffix: OsString::new(),
            random_len: DEFAULT_RANDOM_LEN,
        }
    }
}

impl Builder {
    /// The defaults: prefix `.tmp`, 6 random characters, no suffix.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The text before the random characters.
    pub fn prefix<S: AsRef<OsStr> + ?Sized>(&mut self, prefix: &S) -> &mut Self {
        prefix.as_ref().clone_into(&mut self.prefix);
        self
    }

    /// The text after the random characters.
    pub fn suffix<S: AsRef<OsStr> + ?Sized>(&mut self, suffix: &S) -> &mut Self {
        suffix.as_ref().clone_into(&mut self.suffix);
        self
    }

    /// How many random characters the name has. With 0 the name is fixed
    /// and creation is not retried.
    pub fn rand_bytes(&mut self, random_len: usize) -> &mut Self {
        self.random_len = random_len;
        self
    }

    /// A named temporary file in [`std::env::temp_dir`].
    ///
    /// # Errors
    ///
    /// When no file could be created.
    pub fn tempfile(&self) -> io::Result<NamedTempFile> {
        self.tempfile_in(std::env::temp_dir())
    }

    /// A named temporary file in `dir`.
    ///
    /// # Errors
    ///
    /// When no file could be created.
    pub fn tempfile_in<P: AsRef<Path>>(&self, dir: P) -> io::Result<NamedTempFile> {
        self.create_in(dir.as_ref(), |path| {
            let file = imp::create_named(&path).map_err(|error| with_path(error, &path))?;
            Ok(NamedTempFile {
                path: TempPath {
                    path: path.into_boxed_path(),
                    keep: false,
                },
                file,
            })
        })
    }

    /// A temporary directory in [`std::env::temp_dir`].
    ///
    /// # Errors
    ///
    /// When no directory could be created.
    pub fn tempdir(&self) -> io::Result<TempDir> {
        self.tempdir_in(std::env::temp_dir())
    }

    /// A temporary directory in `dir`.
    ///
    /// # Errors
    ///
    /// When no directory could be created.
    pub fn tempdir_in<P: AsRef<Path>>(&self, dir: P) -> io::Result<TempDir> {
        self.create_in(dir.as_ref(), |path| {
            imp::create_dir(&path).map_err(|error| with_path(error, &path))?;
            Ok(TempDir {
                path: path.into_boxed_path(),
                keep: false,
            })
        })
    }

    /// Tries fresh random names in `dir` until `create` does not report
    /// `AlreadyExists`.
    fn create_in<R>(
        &self,
        dir: &Path,
        mut create: impl FnMut(PathBuf) -> io::Result<R>,
    ) -> io::Result<R> {
        let absolute;
        let dir = if dir.is_absolute() {
            dir
        } else {
            absolute = std::env::current_dir()?.join(dir);
            &absolute
        };
        let retries = if self.random_len == 0 { 1 } else { RETRIES };
        for _ in 0..retries {
            let path = dir.join(self.name()?);
            match create(path) {
                Err(error)
                    if retries > 1
                        && matches!(
                            error.kind(),
                            io::ErrorKind::AlreadyExists | io::ErrorKind::AddrInUse
                        ) => {}
                result => return result,
            }
        }
        Err(with_path(
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "too many temporary files exist",
            ),
            dir,
        ))
    }

    fn name(&self) -> io::Result<OsString> {
        let mut name =
            OsString::with_capacity(self.prefix.len() + self.random_len + self.suffix.len());
        name.push(&self.prefix);
        name.push(random_alphanumeric(self.random_len)?);
        name.push(&self.suffix);
        Ok(name)
    }
}

/// `len` characters from `[A-Za-z0-9]`, uniformly, from the OS generator. A
/// generator that refuses (a seccomp policy, say) is an error, not a panic.
fn random_alphanumeric(len: usize) -> io::Result<String> {
    let mut out = String::with_capacity(len);
    let mut pool = [0_u8; 32];
    while out.len() < len {
        bruhs_random::try_fill(&mut pool)?;
        // 248 = 4 × 62: bytes at or above it would bias the low letters.
        for byte in pool.iter().filter(|&&byte| byte < 248) {
            if out.len() == len {
                break;
            }
            out.push(char::from(ALPHANUMERIC[usize::from(byte % 62)]));
        }
    }
    Ok(out)
}

/// An I/O error that also names the path it concerns, keeping its kind.
#[derive(Debug)]
struct PathError {
    path: PathBuf,
    error: io::Error,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at path {:?}", self.error, self.path)
    }
}

impl error::Error for PathError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        self.error.source()
    }
}

fn with_path(error: io::Error, path: &Path) -> io::Error {
    io::Error::new(
        error.kind(),
        PathError {
            path: path.to_path_buf(),
            error,
        },
    )
}

/// A directory removed with everything in it when dropped.
pub struct TempDir {
    path: Box<Path>,
    keep: bool,
}

impl TempDir {
    /// A new empty directory in [`std::env::temp_dir`].
    ///
    /// # Errors
    ///
    /// When the directory cannot be created.
    pub fn new() -> io::Result<TempDir> {
        Builder::new().tempdir()
    }

    /// A new empty directory in `dir`.
    ///
    /// # Errors
    ///
    /// When the directory cannot be created.
    pub fn new_in<P: AsRef<Path>>(dir: P) -> io::Result<TempDir> {
        Builder::new().tempdir_in(dir)
    }

    /// The directory's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Stops the cleanup and returns the path; the directory stays.
    #[must_use]
    pub fn keep(mut self) -> PathBuf {
        self.keep = true;
        mem::replace(&mut self.path, PathBuf::new().into_boxed_path()).into()
    }

    /// Removes the directory now, reporting any error.
    ///
    /// # Errors
    ///
    /// When the tree cannot be removed completely.
    pub fn close(mut self) -> io::Result<()> {
        let result = fs::remove_dir_all(&self.path).map_err(|error| with_path(error, &self.path));
        self.keep = true;
        result
    }
}

impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl fmt::Debug for TempDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TempDir").field("path", &self.path).finish()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// The path of a temporary file, removed when dropped.
pub struct TempPath {
    path: Box<Path>,
    keep: bool,
}

impl TempPath {
    /// Removes the file now, reporting any error.
    ///
    /// # Errors
    ///
    /// When the file cannot be removed.
    pub fn close(mut self) -> io::Result<()> {
        let result = fs::remove_file(&self.path).map_err(|error| with_path(error, &self.path));
        self.keep = true;
        result
    }

    /// Moves the file to `new_path`, replacing what is there. The file stops
    /// being temporary.
    ///
    /// # Errors
    ///
    /// When the rename fails; the error carries this path back.
    pub fn persist<P: AsRef<Path>>(mut self, new_path: P) -> Result<(), PathPersistError> {
        match imp::persist(&self.path, new_path.as_ref(), true) {
            Ok(()) => {
                self.keep = true;
                Ok(())
            }
            Err(error) => Err(PathPersistError { error, path: self }),
        }
    }

    /// Moves the file to `new_path` unless something is already there.
    ///
    /// # Errors
    ///
    /// When `new_path` exists or the move fails; the error carries this path
    /// back.
    pub fn persist_noclobber<P: AsRef<Path>>(
        mut self,
        new_path: P,
    ) -> Result<(), PathPersistError> {
        match imp::persist(&self.path, new_path.as_ref(), false) {
            Ok(()) => {
                self.keep = true;
                Ok(())
            }
            Err(error) => Err(PathPersistError { error, path: self }),
        }
    }

    /// Stops the cleanup and returns the path; the file stays where it is.
    ///
    /// # Errors
    ///
    /// When (on Windows) the temporary attribute cannot be cleared.
    pub fn keep(mut self) -> Result<PathBuf, PathPersistError> {
        match imp::keep(&self.path) {
            Ok(()) => {
                self.keep = true;
                Ok(mem::replace(&mut self.path, PathBuf::new().into_boxed_path()).into())
            }
            Err(error) => Err(PathPersistError { error, path: self }),
        }
    }
}

impl Deref for TempPath {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempPath {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<OsStr> for TempPath {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}

impl fmt::Debug for TempPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.path.fmt(f)
    }
}

impl Drop for TempPath {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// A [`TempPath`] that could not be persisted, handed back with the error.
#[derive(Debug)]
pub struct PathPersistError {
    /// Why it failed.
    pub error: io::Error,
    /// The path, still temporary.
    pub path: TempPath,
}

impl From<PathPersistError> for io::Error {
    fn from(error: PathPersistError) -> Self {
        error.error
    }
}

impl From<PathPersistError> for TempPath {
    fn from(error: PathPersistError) -> Self {
        error.path
    }
}

impl fmt::Display for PathPersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to persist temporary file path: {}", self.error)
    }
}

impl error::Error for PathPersistError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.error)
    }
}

/// An open file with a name, removed when dropped unless persisted or kept.
pub struct NamedTempFile {
    path: TempPath,
    file: File,
}

impl NamedTempFile {
    /// A new file in [`std::env::temp_dir`].
    ///
    /// # Errors
    ///
    /// When no file could be created.
    pub fn new() -> io::Result<NamedTempFile> {
        Builder::new().tempfile()
    }

    /// A new file in `dir`.
    ///
    /// # Errors
    ///
    /// When no file could be created.
    pub fn new_in<P: AsRef<Path>>(dir: P) -> io::Result<NamedTempFile> {
        Builder::new().tempfile_in(dir)
    }

    /// A new file in [`std::env::temp_dir`] whose name ends with `suffix`.
    ///
    /// # Errors
    ///
    /// When no file could be created.
    pub fn with_suffix<S: AsRef<OsStr>>(suffix: S) -> io::Result<NamedTempFile> {
        Builder::new().suffix(&suffix).tempfile()
    }

    /// The file's path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The open file.
    #[must_use]
    pub fn as_file(&self) -> &File {
        &self.file
    }

    /// The open file, mutably.
    pub fn as_file_mut(&mut self) -> &mut File {
        &mut self.file
    }

    /// A second handle to the same file, checked to still be the same file.
    ///
    /// # Errors
    ///
    /// When the path cannot be opened or now names a different file.
    pub fn reopen(&self) -> io::Result<File> {
        imp::reopen(&self.file, &self.path).map_err(|error| with_path(error, &self.path))
    }

    /// Closes and removes the file now, reporting any error.
    ///
    /// # Errors
    ///
    /// When the file cannot be removed.
    pub fn close(self) -> io::Result<()> {
        let Self { path, file } = self;
        drop(file);
        path.close()
    }

    /// Moves the file to `new_path`, replacing what is there, and returns
    /// the open file.
    ///
    /// # Errors
    ///
    /// When the rename fails; the error carries the temporary file back.
    pub fn persist<P: AsRef<Path>>(self, new_path: P) -> Result<File, PersistError> {
        let Self { path, file } = self;
        match path.persist(new_path) {
            Ok(()) => Ok(file),
            Err(PathPersistError { error, path }) => Err(PersistError {
                error,
                file: NamedTempFile { path, file },
            }),
        }
    }

    /// Moves the file to `new_path` unless something is already there.
    ///
    /// # Errors
    ///
    /// When `new_path` exists or the move fails; the error carries the
    /// temporary file back.
    pub fn persist_noclobber<P: AsRef<Path>>(self, new_path: P) -> Result<File, PersistError> {
        let Self { path, file } = self;
        match path.persist_noclobber(new_path) {
            Ok(()) => Ok(file),
            Err(PathPersistError { error, path }) => Err(PersistError {
                error,
                file: NamedTempFile { path, file },
            }),
        }
    }

    /// Stops the cleanup and returns the open file and its path.
    ///
    /// # Errors
    ///
    /// When (on Windows) the temporary attribute cannot be cleared.
    pub fn keep(self) -> Result<(File, PathBuf), PersistError> {
        let Self { path, file } = self;
        match path.keep() {
            Ok(path) => Ok((file, path)),
            Err(PathPersistError { error, path }) => Err(PersistError {
                error,
                file: NamedTempFile { path, file },
            }),
        }
    }

    /// Closes the file and keeps only the self-removing path.
    #[must_use]
    pub fn into_temp_path(self) -> TempPath {
        self.path
    }

    /// The open file and the self-removing path, separately.
    #[must_use]
    pub fn into_parts(self) -> (File, TempPath) {
        (self.file, self.path)
    }
}

impl fmt::Debug for NamedTempFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NamedTempFile({:?})", self.path)
    }
}

impl AsRef<Path> for NamedTempFile {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Read for NamedTempFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file
            .read(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> io::Result<usize> {
        self.file
            .read_to_end(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn read_to_string(&mut self, buf: &mut String) -> io::Result<usize> {
        self.file
            .read_to_string(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> io::Result<()> {
        self.file
            .read_exact(buf)
            .map_err(|error| with_path(error, &self.path))
    }
}

impl Write for NamedTempFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file
            .write(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file
            .flush()
            .map_err(|error| with_path(error, &self.path))
    }

    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        self.file
            .write_all(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> io::Result<()> {
        self.file
            .write_fmt(args)
            .map_err(|error| with_path(error, &self.path))
    }
}

impl Seek for NamedTempFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.file
            .seek(position)
            .map_err(|error| with_path(error, &self.path))
    }
}

impl Read for &NamedTempFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&self.file)
            .read(buf)
            .map_err(|error| with_path(error, &self.path))
    }
}

impl Write for &NamedTempFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&self.file)
            .write(buf)
            .map_err(|error| with_path(error, &self.path))
    }

    fn flush(&mut self) -> io::Result<()> {
        (&self.file)
            .flush()
            .map_err(|error| with_path(error, &self.path))
    }
}

impl Seek for &NamedTempFile {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        (&self.file)
            .seek(position)
            .map_err(|error| with_path(error, &self.path))
    }
}

/// A [`NamedTempFile`] that could not be persisted, handed back with the
/// error.
#[derive(Debug)]
pub struct PersistError {
    /// Why it failed.
    pub error: io::Error,
    /// The file, still open and temporary.
    pub file: NamedTempFile,
}

impl From<PersistError> for io::Error {
    fn from(error: PersistError) -> Self {
        error.error
    }
}

impl From<PersistError> for NamedTempFile {
    fn from(error: PersistError) -> Self {
        error.file
    }
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "failed to persist temporary file: {}", self.error)
    }
}

impl error::Error for PersistError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.error)
    }
}

#[cfg(unix)]
mod imp {
    use super::{Builder, OpenOptions};
    use std::fs::{self, File};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    use std::path::Path;

    pub(super) fn create_named(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
    }

    pub(super) fn create_dir(path: &Path) -> io::Result<()> {
        fs::DirBuilder::new().mode(0o700).create(path)
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub(super) fn create_unnamed(dir: &Path) -> io::Result<File> {
        let unnamed = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_TMPFILE)
            .mode(0o600)
            .open(dir);
        match unnamed {
            Ok(file) => Ok(file),
            // Kernels or file systems without O_TMPFILE.
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(libc::EOPNOTSUPP | libc::EISDIR | libc::ENOENT)
                ) =>
            {
                create_then_unlink(dir)
            }
            Err(error) => Err(error),
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pub(super) fn create_unnamed(dir: &Path) -> io::Result<File> {
        create_then_unlink(dir)
    }

    fn create_then_unlink(dir: &Path) -> io::Result<File> {
        Builder::new().create_in(dir, |path| {
            let file = create_named(&path)?;
            let _ = fs::remove_file(&path);
            Ok(file)
        })
    }

    pub(super) fn reopen(file: &File, path: &Path) -> io::Result<File> {
        let reopened = OpenOptions::new().read(true).write(true).open(path)?;
        let (old, new) = (file.metadata()?, reopened.metadata()?);
        if old.dev() != new.dev() || old.ino() != new.ino() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "original tempfile has been replaced",
            ));
        }
        Ok(reopened)
    }

    pub(super) fn persist(old: &Path, new: &Path, overwrite: bool) -> io::Result<()> {
        if overwrite {
            return fs::rename(old, new);
        }
        match rename_noreplace(old, new) {
            Some(result) => result,
            None => {
                // No atomic no-replace rename here: a hard link fails on an
                // existing target, then the temporary name goes.
                fs::hard_link(old, new)?;
                let _ = fs::remove_file(old);
                Ok(())
            }
        }
    }

    pub(super) fn keep(_path: &Path) -> io::Result<()> {
        Ok(())
    }

    fn c_path(path: &Path) -> io::Result<std::ffi::CString> {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::CString::new(path.as_os_str().as_bytes())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path contains a NUL byte"))
    }

    /// `Some` with the outcome where the OS has an atomic rename that
    /// refuses an existing target; `None` where it does not (the caller
    /// falls back to link + unlink).
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn rename_noreplace(old: &Path, new: &Path) -> Option<io::Result<()>> {
        let (old, new) = match (c_path(old), c_path(new)) {
            (Ok(old), Ok(new)) => (old, new),
            (Err(error), _) | (_, Err(error)) => return Some(Err(error)),
        };
        // SAFETY: both pointers are NUL-terminated strings that outlive the
        // call.
        if unsafe { libc::renamex_np(old.as_ptr(), new.as_ptr(), libc::RENAME_EXCL) } == 0 {
            return Some(Ok(()));
        }
        let error = io::Error::last_os_error();
        // Volumes that do not support RENAME_EXCL answer ENOTSUP/EINVAL.
        match error.raw_os_error() {
            Some(libc::ENOTSUP | libc::EINVAL) => None,
            _ => Some(Err(error)),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn rename_noreplace(old: &Path, new: &Path) -> Option<io::Result<()>> {
        use std::sync::atomic::{AtomicBool, Ordering};
        static UNSUPPORTED: AtomicBool = AtomicBool::new(false);
        if UNSUPPORTED.load(Ordering::Relaxed) {
            return None;
        }
        let (old, new) = match (c_path(old), c_path(new)) {
            (Ok(old), Ok(new)) => (old, new),
            (Err(error), _) | (_, Err(error)) => return Some(Err(error)),
        };
        // SAFETY: renameat2 takes two directory descriptors (the current
        // directory here), two NUL-terminated paths that outlive the call,
        // and flags; the raw syscall avoids depending on a libc wrapper.
        let result = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                old.as_ptr(),
                libc::AT_FDCWD,
                new.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if result == 0 {
            return Some(Ok(()));
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOSYS) => {
                UNSUPPORTED.store(true, Ordering::Relaxed);
                None
            }
            // The file system does not support the flag.
            Some(libc::EINVAL) => None,
            _ => Some(Err(error)),
        }
    }

    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android"
    )))]
    fn rename_noreplace(_old: &Path, _new: &Path) -> Option<io::Result<()>> {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::{Builder, OpenOptions};
    use std::fs::{self, File};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
    use std::path::Path;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, ReOpenFile, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, MOVEFILE_REPLACE_EXISTING,
    };

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    pub(super) fn create_named(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .custom_flags(FILE_ATTRIBUTE_TEMPORARY)
            .open(path)
    }

    pub(super) fn create_dir(path: &Path) -> io::Result<()> {
        fs::create_dir(path)
    }

    pub(super) fn create_unnamed(dir: &Path) -> io::Result<File> {
        Builder::new().create_in(dir, |path| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .share_mode(0)
                .custom_flags(FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE)
                .open(path)
        })
    }

    pub(super) fn reopen(file: &File, _path: &Path) -> io::Result<File> {
        // SAFETY: the handle is the live handle of `file`; ReOpenFile returns
        // a new handle (owned by the File built from it) or
        // INVALID_HANDLE_VALUE.
        unsafe {
            let handle = ReOpenFile(
                file.as_raw_handle() as HANDLE,
                FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                FILE_SHARE_DELETE | FILE_SHARE_READ | FILE_SHARE_WRITE,
                0,
            );
            if handle == INVALID_HANDLE_VALUE {
                Err(io::Error::last_os_error())
            } else {
                Ok(File::from_raw_handle(handle as RawHandle))
            }
        }
    }

    pub(super) fn keep(path: &Path) -> io::Result<()> {
        let path = wide(path);
        // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives the
        // call.
        if unsafe { SetFileAttributesW(path.as_ptr(), FILE_ATTRIBUTE_NORMAL) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn persist(old: &Path, new: &Path, overwrite: bool) -> io::Result<()> {
        let (old, new) = (wide(old), wide(new));
        // SAFETY: both are NUL-terminated UTF-16 strings that outlive the
        // calls.
        unsafe {
            if SetFileAttributesW(old.as_ptr(), FILE_ATTRIBUTE_NORMAL) == 0 {
                return Err(io::Error::last_os_error());
            }
            let flags = if overwrite {
                MOVEFILE_REPLACE_EXISTING
            } else {
                0
            };
            if MoveFileExW(old.as_ptr(), new.as_ptr(), flags) == 0 {
                let error = io::Error::last_os_error();
                let _ = SetFileAttributesW(old.as_ptr(), FILE_ATTRIBUTE_TEMPORARY);
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
