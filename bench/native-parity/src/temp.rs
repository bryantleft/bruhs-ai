//! tempfile 3.27.0 against `bruhs_os::temp`, side by side on this machine:
//! name shape, location, permissions, exclusive creation, persist and
//! persist_noclobber, keep/close, drop cleanup, unnamed files and reopen.

use crate::common::{Rng, Tally};
use bruhs_os::temp as ours;
use std::fs;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const PREFIXES: &[&str] = &["", ".tmp", "pre-", ".bruhs-stage-", "日本-"];
const SUFFIXES: &[&str] = &["", ".wav", ".partial", ".json"];

/// (prefix, random part, suffix) lengths and whether the random part is
/// `[A-Za-z0-9]`.
fn shape(path: &Path, prefix: &str, suffix: &str) -> (bool, usize, bool, bool) {
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let random = name
        .strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(suffix))
        .unwrap_or("");
    (
        name.starts_with(prefix) && name.ends_with(suffix),
        random.len(),
        random.bytes().all(|b| b.is_ascii_alphanumeric()),
        path.is_absolute(),
    )
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn read_all(mut file: impl Read + Seek) -> String {
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut text = String::new();
    file.read_to_string(&mut text).unwrap();
    text
}

pub fn run() -> Vec<Tally> {
    let mut names = Tally::new("names: prefix/random/suffix shape, folder, absolute");
    let mut perms = Tally::new("permissions: files 0600 (dirs: see note)");
    let mut exclusive = Tally::new("exclusive creation: fixed name twice, error kind");
    let mut persist = Tally::new("persist/persist_noclobber/into_parts: results + files");
    let mut cleanup = Tally::new("drop/keep/close cleanup + close errors");
    let mut unnamed = Tally::new("tempfile(): no directory entry, read/write");
    let mut reopen = Tally::new("reopen: same file; replaced path refused");
    let root = std::env::temp_dir().join(format!("bruhs-native-parity-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let mut gen = Rng(0x7e3b_f11e);

    for round in 0..2_000 {
        let prefix = *gen.pick(PREFIXES);
        let suffix = *gen.pick(SUFFIXES);
        let random = gen.below(12);
        let random = if random == 0 { 1 } else { random };

        // Names in the default folder and in a given (sometimes relative) one.
        let a = tempfile::Builder::new()
            .prefix(prefix)
            .suffix(suffix)
            .rand_bytes(random)
            .tempfile_in(&root)
            .unwrap();
        let b = ours::Builder::new()
            .prefix(prefix)
            .suffix(suffix)
            .rand_bytes(random)
            .tempfile_in(&root)
            .unwrap();
        names.eq(
            (prefix, suffix, random),
            shape(a.path(), prefix, suffix),
            shape(b.path(), prefix, suffix),
        );
        names.eq(round, a.path().parent(), b.path().parent());
        let (da, db) = (tempfile::tempdir().unwrap(), ours::tempdir().unwrap());
        names.eq(
            round,
            (shape(da.path(), ".tmp", ""), da.path().parent()),
            (shape(db.path(), ".tmp", ""), db.path().parent()),
        );
        #[cfg(unix)]
        {
            perms.eq(round, mode(a.path()), mode(b.path()));
            if round == 0 {
                perms.notes.push(format!(
                    "directories: tempfile {:o} (umask default), ours {:o} (owner only) — deliberate, no caller relies on others reading them",
                    mode(da.path()),
                    mode(db.path())
                ));
            }
        }

        // Exclusive creation with a fixed name: the second attempt fails.
        let fixed = format!("fixed-{round}");
        let first_a = tempfile::Builder::new()
            .prefix(&fixed)
            .rand_bytes(0)
            .tempfile_in(&root)
            .unwrap();
        let again_a = tempfile::Builder::new()
            .prefix(&fixed)
            .rand_bytes(0)
            .tempfile_in(&root)
            .map(|_| ())
            .map_err(|e| e.kind());
        drop(first_a);
        let first_b = ours::Builder::new()
            .prefix(&fixed)
            .rand_bytes(0)
            .tempfile_in(&root)
            .unwrap();
        let again_b = ours::Builder::new()
            .prefix(&fixed)
            .rand_bytes(0)
            .tempfile_in(&root)
            .map(|_| ())
            .map_err(|e| e.kind());
        drop(first_b);
        exclusive.eq(round, again_a, again_b);
        let dir_again = |theirs: bool| {
            let name = format!("fixeddir-{round}-{theirs}");
            if theirs {
                let _keep = tempfile::Builder::new()
                    .prefix(&name)
                    .rand_bytes(0)
                    .tempdir_in(&root)
                    .unwrap();
                tempfile::Builder::new()
                    .prefix(&name)
                    .rand_bytes(0)
                    .tempdir_in(&root)
                    .map(|_| ())
                    .map_err(|e| (e.kind(), e.to_string().contains(" at path ")))
            } else {
                let _keep = ours::Builder::new()
                    .prefix(&name)
                    .rand_bytes(0)
                    .tempdir_in(&root)
                    .unwrap();
                ours::Builder::new()
                    .prefix(&name)
                    .rand_bytes(0)
                    .tempdir_in(&root)
                    .map(|_| ())
                    .map_err(|e| (e.kind(), e.to_string().contains(" at path ")))
            }
        };
        exclusive.eq(round, dir_again(true), dir_again(false));
        let missing = root.join(format!("missing-{round}"));
        exclusive.eq(
            round,
            tempfile::tempdir_in(&missing).map(|_| ()).map_err(|e| {
                (
                    e.kind(),
                    e.to_string().ends_with(&format!("at path {missing:?}")),
                )
            }),
            ours::tempdir_in(&missing).map(|_| ()).map_err(|e| {
                (
                    e.kind(),
                    e.to_string().ends_with(&format!("at path {missing:?}")),
                )
            }),
        );

        // Persisting: replace, refuse, missing folder, from parts.
        let body = format!("body {round} {}", gen.next());
        let check_persist = |theirs: bool, tag: &str| -> Vec<String> {
            let dir = root.join(format!("persist-{round}-{tag}"));
            fs::create_dir_all(&dir).unwrap();
            let target = dir.join("target");
            fs::write(&target, "old").unwrap();
            let mut log = Vec::new();
            macro_rules! scenario {
                ($m:ident) => {{
                    let mut file = $m::NamedTempFile::new_in(&dir).unwrap();
                    file.write_all(body.as_bytes()).unwrap();
                    let temp_path = file.path().to_path_buf();
                    let refused = file.persist_noclobber(&target).unwrap_err();
                    log.push(format!(
                        "{:?} {} {}",
                        refused.error.kind(),
                        fs::read_to_string(&target).unwrap(),
                        temp_path.exists()
                    ));
                    log.push(
                        refused
                            .to_string()
                            .starts_with("failed to persist temporary file: ")
                            .to_string(),
                    );
                    let file = refused.file;
                    let persisted = file.persist(&target).unwrap();
                    log.push(format!(
                        "{} {} {}",
                        read_all(persisted),
                        fs::read_to_string(&target).unwrap(),
                        temp_path.exists()
                    ));
                    let fresh = dir.join("fresh");
                    $m::NamedTempFile::new_in(&dir)
                        .unwrap()
                        .persist_noclobber(&fresh)
                        .unwrap();
                    log.push(format!("{}", fresh.is_file()));
                    let lost = $m::NamedTempFile::new_in(&dir)
                        .unwrap()
                        .persist(dir.join("no/such"))
                        .unwrap_err();
                    let lost_path = lost.file.path().to_path_buf();
                    log.push(format!("{:?} {}", lost.error.kind(), lost_path.exists()));
                    drop(lost);
                    log.push(format!("{}", lost_path.exists()));
                    let (mut part, path) = $m::NamedTempFile::new_in(&dir).unwrap().into_parts();
                    part.write_all(b"parts").unwrap();
                    drop(part);
                    let parts_target = dir.join("parts");
                    path.persist(&parts_target).unwrap();
                    log.push(fs::read_to_string(&parts_target).unwrap());
                    let path = $m::NamedTempFile::new_in(&dir).unwrap().into_temp_path();
                    let error = path.persist_noclobber(&parts_target).unwrap_err();
                    log.push(format!("{:?} {}", error.error.kind(), error.path.exists()));
                    let entries = fs::read_dir(&dir).unwrap().count();
                    log.push(format!("{entries}"));
                }};
            }
            if theirs {
                scenario!(tempfile)
            } else {
                scenario!(ours)
            }
            fs::remove_dir_all(&dir).unwrap();
            log
        };
        persist.eq(round, check_persist(true, "a"), check_persist(false, "b"));

        // Cleanup on drop, keep and close.
        let check_cleanup = |theirs: bool| -> Vec<bool> {
            let mut log = Vec::new();
            macro_rules! scenario {
                ($m:ident) => {{
                    let dir = $m::tempdir_in(&root).unwrap();
                    let path = dir.path().to_path_buf();
                    fs::create_dir_all(path.join("a/b")).unwrap();
                    fs::write(path.join("a/b/c"), "x").unwrap();
                    drop(dir);
                    log.push(path.exists());
                    let kept = $m::tempdir_in(&root).unwrap().keep();
                    log.push(kept.is_dir());
                    fs::remove_dir_all(kept).unwrap();
                    let dir = $m::tempdir_in(&root).unwrap();
                    let path = dir.path().to_path_buf();
                    log.push(dir.close().is_ok() && !path.exists());
                    let file = $m::NamedTempFile::new_in(&root).unwrap();
                    let path = file.path().to_path_buf();
                    drop(file);
                    log.push(path.exists());
                    let (_, kept) = $m::NamedTempFile::new_in(&root).unwrap().keep().unwrap();
                    log.push(kept.is_file());
                    fs::remove_file(kept).unwrap();
                    let file = $m::NamedTempFile::new_in(&root).unwrap();
                    fs::remove_file(file.path()).unwrap();
                    let error = file.close().unwrap_err();
                    log.push(error.kind() == ErrorKind::NotFound);
                    log.push(error.to_string().contains(" at path "));
                }};
            }
            if theirs {
                scenario!(tempfile)
            } else {
                scenario!(ours)
            }
            log
        };
        cleanup.eq(round, check_cleanup(true), check_cleanup(false));

        let check_unnamed = |theirs: bool| -> (String, usize) {
            let dir = root.join(format!("unnamed-{round}-{theirs}"));
            fs::create_dir_all(&dir).unwrap();
            let mut file = if theirs {
                tempfile::tempfile_in(&dir).unwrap()
            } else {
                ours::tempfile_in(&dir).unwrap()
            };
            file.write_all(body.as_bytes()).unwrap();
            let text = read_all(&mut file);
            let entries = fs::read_dir(&dir).unwrap().count();
            fs::remove_dir_all(&dir).unwrap();
            (text, entries)
        };
        unnamed.eq(round, check_unnamed(true), check_unnamed(false));

        let check_reopen = |theirs: bool| -> (String, Result<(), (ErrorKind, bool)>) {
            macro_rules! scenario {
                ($m:ident) => {{
                    let mut file = $m::NamedTempFile::new_in(&root).unwrap();
                    file.write_all(body.as_bytes()).unwrap();
                    let text = read_all(file.reopen().unwrap());
                    let path: PathBuf = file.path().to_path_buf();
                    fs::remove_file(&path).unwrap();
                    fs::write(&path, "impostor").unwrap();
                    let replaced = file.reopen().map(|_| ()).map_err(|e| {
                        (
                            e.kind(),
                            e.to_string()
                                .contains("original tempfile has been replaced"),
                        )
                    });
                    (text, replaced)
                }};
            }
            if theirs {
                scenario!(tempfile)
            } else {
                scenario!(ours)
            }
        };
        reopen.eq(round, check_reopen(true), check_reopen(false));
    }

    // Relative folders resolve against the current directory.
    let cwd = std::env::current_dir().unwrap();
    std::env::set_current_dir(&root).unwrap();
    let (a, b) = (
        tempfile::tempdir_in(".").unwrap(),
        ours::tempdir_in(".").unwrap(),
    );
    names.eq(
        "relative",
        (
            a.path().is_absolute(),
            a.path().parent().map(Path::to_path_buf),
        ),
        (
            b.path().is_absolute(),
            b.path().parent().map(Path::to_path_buf),
        ),
    );
    drop((a, b));
    std::env::set_current_dir(cwd).unwrap();

    let leftover = fs::read_dir(&root).unwrap().count();
    cleanup.check(leftover == 0, || {
        format!("{leftover} entries left in {root:?}")
    });
    fs::remove_dir_all(&root).unwrap();
    vec![names, perms, exclusive, persist, cleanup, unnamed, reopen]
}
