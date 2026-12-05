//! Property tests and counterexample regressions for public `bruhs-core`
//! confinement invariants (`worktrees::inside` and `worktrees::resolve`).

use bruhs_core::worktrees;
use proptest::prelude::*;
use std::path::PathBuf;

fn config() -> ProptestConfig {
    ProptestConfig {
        cases: 64,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

#[cfg(unix)]
#[test]
fn worktree_inside_rejects_dangling_symlink_escape_and_symlink_loop() {
    let root = bruhs_os::temp::tempdir().expect("root tempdir");
    let outside = bruhs_os::temp::tempdir().expect("outside tempdir");

    // A dangling symlink inside `root` pointing outside `root` must NEVER
    // pass `worktrees::inside`.
    let outside_target = outside.path().join("not-created-yet");
    let dangling = root.path().join("wt-escape");
    std::os::unix::fs::symlink(&outside_target, &dangling).expect("dangling symlink");
    assert!(!worktrees::inside(root.path(), &dangling));
    assert!(!worktrees::inside(root.path(), &dangling.join("nested")));

    // A symlink loop inside `root` must also fail closed.
    let loop_a = root.path().join("loop-a");
    let loop_b = root.path().join("loop-b");
    std::os::unix::fs::symlink(&loop_b, &loop_a).expect("loop a");
    std::os::unix::fs::symlink(&loop_a, &loop_b).expect("loop b");
    assert!(!worktrees::inside(root.path(), &loop_a));
    assert!(!worktrees::inside(root.path(), &loop_a.join("child")));

    // A legitimate non-existent child strictly inside `root` is accepted.
    assert!(worktrees::inside(root.path(), &root.path().join("wt-ok")));
    // `root` itself is NOT strictly inside `root`.
    assert!(!worktrees::inside(root.path(), root.path()));
}

proptest! {
    #![proptest_config(config())]

    /// `worktrees::inside` rejects any relative path, any path containing `..`
    /// at any position, and `root` itself, while accepting clean normal
    /// descendants.
    #[test]
    fn prop_worktree_inside_enforces_strict_clean_containment(
        segments in prop::collection::vec("[a-z0-9_-]{1,12}", 1..=4),
        dot_pos in 0usize..5,
    ) {
        let root = bruhs_os::temp::tempdir().expect("root tempdir");
        let mut clean = root.path().to_path_buf();
        let mut rel = PathBuf::from(".");
        for seg in &segments {
            clean.push(seg);
            rel.push(seg);
        }
        prop_assert!(worktrees::inside(root.path(), &clean));
        prop_assert!(!worktrees::inside(root.path(), &rel));

        let mut with_parent = root.path().to_path_buf();
        let insert_at = dot_pos.min(segments.len());
        for (i, seg) in segments.iter().enumerate() {
            if i == insert_at {
                with_parent.push("..");
            }
            with_parent.push(seg);
        }
        if insert_at == segments.len() {
            with_parent.push("..");
        }
        prop_assert!(!worktrees::inside(root.path(), &with_parent));
    }
}
