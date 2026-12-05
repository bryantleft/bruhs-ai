use super::*;
use std::path::PathBuf;

pub(super) async fn run(
    result: &mut Vec<Measurement>,
    records: usize,
    reverse: bool,
    warmups: usize,
    samples: usize,
) {
    // Keep the actual HomePath boundary; never substitute HOME or browse it.
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace")
        .join("target");
    let directory = bruhs_os::temp::Builder::new()
        .prefix("http-read-")
        .tempdir_in(target)
        .expect("private confined filesystem fixture");
    let base = directory.path().canonicalize().expect("fixture path");
    assert!(base.starts_with(
        std::env::home_dir()
            .expect("real home")
            .canonicalize()
            .expect("canonical home")
    ));
    let repo = base.join("repo");
    std::fs::create_dir(&repo).expect("fixture repo");
    let template = base.join("template");
    std::fs::create_dir(&template).expect("empty git template");
    git(
        &repo,
        &[
            "init",
            "-q",
            "--initial-branch=main",
            &format!("--template={}", template.display()),
        ],
    )
    .await;
    let empty = base.join("empty-config");
    std::fs::write(&empty, b"").expect("fixture empty attributes and excludes");
    for (key, value) in [
        ("core.fsmonitor", "false"),
        ("core.abbrev", "7"),
        ("core.autocrlf", "false"),
        ("diff.algorithm", "myers"),
        ("diff.noprefix", "false"),
        (
            "core.attributesFile",
            empty.to_str().expect("fixture attributes"),
        ),
        (
            "core.excludesFile",
            empty.to_str().expect("fixture excludes"),
        ),
    ] {
        git(&repo, &["config", "--local", key, value]).await;
    }
    std::fs::write(repo.join("tracked.txt"), b"base\n").expect("fixture initial content");
    git(&repo, &["add", "--", "tracked.txt"]).await;
    std::fs::write(repo.join("tracked.txt"), b"changed\n").expect("fixture modified content");
    let host = Host::new(&base, None).await;
    let mut cases = cases(&repo);
    assert_eq!(cases.len(), 1);
    if reverse {
        cases.reverse();
    }
    for mut case in cases {
        case.canonical = canonical_paths(&case.expected, &base);
        result.push(
            measure(
                &host,
                case,
                "filesystem",
                records,
                "mixed-directory-unborn-repo",
                warmups,
                samples,
            )
            .await,
        );
    }
    host.close().await;
    let path = directory.path().to_owned();
    directory
        .close()
        .expect("remove confined filesystem fixture");
    assert!(!path.exists(), "filesystem fixture cleanup");
}

async fn git(repo: &Path, args: &[&str]) {
    let output = tokio::process::Command::new("git")
        .args(args)
        .current_dir(repo)
        .kill_on_drop(true)
        .output()
        .await
        .expect("fixture git command");
    assert!(
        output.status.success(),
        "fixture git failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn cases(repo: &Path) -> Vec<ReadCase> {
    vec![ReadCase::post(
        "git-branches-unborn",
        "POST /api/agent/git-branches",
        json!({"path":repo}),
        json!({"branches":[],"current":null}),
    )]
}

fn canonical_paths(value: &Value, base: &Path) -> Value {
    match value {
        Value::String(text) => {
            let path = PathBuf::from(text);
            match path.strip_prefix(base) {
                Ok(relative) if path.is_absolute() => {
                    json!(format!("$fixture/{}", relative.display()).trim_end_matches('/'))
                }
                _ => value.clone(),
            }
        }
        Value::Array(values) => Value::Array(
            values
                .iter()
                .map(|value| canonical_paths(value, base))
                .collect(),
        ),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), canonical_paths(value, base)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

#[tokio::test]
async fn branch_listing_preserves_the_real_home_boundary() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace")
        .join("target");
    let directory = bruhs_os::temp::Builder::new()
        .prefix("http-boundary-")
        .tempdir_in(target)
        .expect("private boundary fixture");
    let host = Host::new(directory.path(), None).await;
    let case = ReadCase::post(
        "outside-branches",
        "POST /api/agent/git-branches",
        json!({"path":"/"}),
        json!({"error":"Path must be within your home directory"}),
    )
    .error(403);
    let _ = measure(&host, case, "filesystem", 0, "boundary", 0, 1).await;
    host.close().await;
}
