use super::*;

fn name_of(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn shaped(name: &str, prefix: &str, random: usize, suffix: &str) -> bool {
    name.len() == prefix.len() + random + suffix.len()
        && name.starts_with(prefix)
        && name.ends_with(suffix)
        && name[prefix.len()..prefix.len() + random]
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric())
}

#[test]
fn names_have_prefix_random_part_and_suffix() {
    let root = tempdir().unwrap();
    assert!(shaped(&name_of(root.path()), ".tmp", 6, ""));
    assert_eq!(
        root.path().parent().unwrap(),
        std::env::temp_dir().as_path()
    );
    let file = Builder::new()
        .prefix("pre-")
        .suffix(".wav")
        .rand_bytes(10)
        .tempfile_in(root.path())
        .unwrap();
    assert!(shaped(&name_of(file.path()), "pre-", 10, ".wav"));
    assert!(shaped(
        &name_of(NamedTempFile::with_suffix(".x").unwrap().path()),
        ".tmp",
        6,
        ".x"
    ));
}

#[test]
fn drop_removes_files_and_trees() {
    let root = tempdir().unwrap();
    let dir = tempdir_in(root.path()).unwrap();
    let dir_path = dir.path().to_path_buf();
    fs::create_dir_all(dir_path.join("a/b")).unwrap();
    fs::write(dir_path.join("a/b/c"), "x").unwrap();
    let file = NamedTempFile::new_in(root.path()).unwrap();
    let file_path = file.path().to_path_buf();
    assert!(file_path.exists() && dir_path.exists());
    drop(file);
    drop(dir);
    assert!(!file_path.exists() && !dir_path.exists());
}

#[test]
fn keep_and_close() {
    let root = tempdir().unwrap();
    let kept = tempdir_in(root.path()).unwrap().keep();
    assert!(kept.is_dir());
    let (_, kept_file) = NamedTempFile::new_in(root.path()).unwrap().keep().unwrap();
    assert!(kept_file.is_file());
    let dir = tempdir_in(root.path()).unwrap();
    let path = dir.path().to_path_buf();
    dir.close().unwrap();
    assert!(!path.exists());
    let file = NamedTempFile::new_in(root.path()).unwrap();
    let path = file.path().to_path_buf();
    fs::remove_file(&path).unwrap();
    let error = file.close().unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(error.to_string().contains(" at path "), "{error}");
}

#[test]
fn persist_replaces_and_noclobber_refuses() {
    let root = tempdir().unwrap();
    let target = root.path().join("target");
    fs::write(&target, "old").unwrap();

    let mut file = NamedTempFile::new_in(root.path()).unwrap();
    file.write_all(b"new").unwrap();
    let error = file.persist_noclobber(&target).unwrap_err();
    assert_eq!(error.error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&target).unwrap(), "old");
    // The file comes back, still temporary and still at its own path.
    let file = error.file;
    assert!(file.path().exists());

    let temp_path = file.path().to_path_buf();
    let mut persisted = file.persist(&target).unwrap();
    assert!(!temp_path.exists());
    persisted.seek(SeekFrom::Start(0)).unwrap();
    let mut text = String::new();
    persisted.read_to_string(&mut text).unwrap();
    assert_eq!(text, "new");
    assert_eq!(fs::read_to_string(&target).unwrap(), "new");

    let fresh = root.path().join("fresh");
    NamedTempFile::new_in(root.path())
        .unwrap()
        .persist_noclobber(&fresh)
        .unwrap();
    assert!(fresh.is_file());
    // A failed persist into a missing folder leaves the file temporary.
    let error = NamedTempFile::new_in(root.path())
        .unwrap()
        .persist(root.path().join("missing/x"))
        .unwrap_err();
    let path = error.file.path().to_path_buf();
    assert!(path.exists());
    drop(error);
    assert!(!path.exists());
}

#[test]
fn temp_path_persists_and_cleans_up() {
    let root = tempdir().unwrap();
    let (mut file, path) = NamedTempFile::new_in(root.path()).unwrap().into_parts();
    file.write_all(b"parts").unwrap();
    drop(file);
    let target = root.path().join("from-parts");
    path.persist(&target).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "parts");
    let path = NamedTempFile::new_in(root.path()).unwrap().into_temp_path();
    let owned = path.to_path_buf();
    assert!(owned.exists());
    drop(path);
    assert!(!owned.exists());
}

#[test]
fn unnamed_files_leave_no_entry() {
    let root = tempdir().unwrap();
    let mut file = tempfile_in(root.path()).unwrap();
    file.write_all(b"scratch").unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    assert_eq!(text, "scratch");
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    tempfile().unwrap();
}

#[test]
fn reopen_reads_the_same_file() {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(b"shared").unwrap();
    let mut again = file.reopen().unwrap();
    let mut text = String::new();
    again.read_to_string(&mut text).unwrap();
    assert_eq!(text, "shared");
}

#[test]
fn relative_folders_resolve_against_the_current_directory() {
    let dir = tempdir_in(".").unwrap();
    assert!(dir.path().is_absolute());
    assert_eq!(
        dir.path().parent().unwrap(),
        std::env::current_dir().unwrap()
    );
}

#[test]
fn fixed_names_are_not_retried() {
    let root = tempdir().unwrap();
    let mut builder = Builder::new();
    builder.prefix("fixed").rand_bytes(0);
    let first = builder.tempdir_in(root.path()).unwrap();
    assert_eq!(name_of(first.path()), "fixed");
    let error = builder.tempdir_in(root.path()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert!(error.to_string().contains("at path"), "{error}");
}

#[test]
fn creation_errors_name_the_path() {
    let root = tempdir().unwrap();
    let missing = root.path().join("missing");
    let error = tempdir_in(&missing).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(error.to_string().contains("missing"), "{error}");
    let error = NamedTempFile::new_in(&missing).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert!(error.to_string().contains("missing"), "{error}");
}

#[cfg(unix)]
#[test]
fn files_are_private_and_directories_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let mode = fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    let file = NamedTempFile::new_in(dir.path()).unwrap();
    let mode = fs::metadata(file.path()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn names_do_not_repeat() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..2_000 {
        assert!(seen.insert(random_alphanumeric(6).unwrap()));
    }
    let all: String = (0..200).map(|_| random_alphanumeric(31).unwrap()).collect();
    // All 62 characters show up in 6200 draws.
    let distinct: std::collections::HashSet<char> = all.chars().collect();
    assert_eq!(distinct.len(), 62);
}
