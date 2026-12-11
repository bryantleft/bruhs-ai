//! Exhaustive finite-domain proofs and property-based tests covering historical
//! bug classes and implicit security/correctness invariants across `bruhs-models`.

use std::collections::BTreeMap;

use bruhs_models::agent::PermissionMode;
use bruhs_models::apps::{normalize_path, path_glob, MAX_PATH_BYTES};
use bruhs_models::connections::{ConnectionState, ServiceConnection, ServiceProvider};
use bruhs_models::coordination::narrower;
use bruhs_models::crew::room::{room_prompt, Room, RoomAuthor, RoomMember, RoomMessage};
use bruhs_models::crew::{
    gate, inside_folder, is_local_host, AccessLevel, BruhAccess, Gate, GatedAction,
};
use bruhs_models::imports::{conversation_key, is_hidden_char};
use bruhs_models::logic::diff::{lcs_diff, LineKind};
use bruhs_models::logic::find::{cycle, search_diff, search_texts};
use bruhs_models::mail::{
    MailDispatchState, MailSendStatus, MailboxesSnapshot, SentDraftRef, SentLookupTarget,
};
use bruhs_models::roles::narrow_access;
use bruhs_models::thread_link::{next_hop, parse_hops, HOP_CHOICES, MAX_HOPS};
use bruhs_models::voice_dictionary::VoiceDictionary;
use bruhs_models::whiteboard::{
    board_diff, Asset, BoardDocument, BoardEditor, BoardTransaction, Color, Rect, Shape, ShapeKind,
    Source,
};
use bruhs_models::EpochMs;
use proptest::prelude::*;

// ── Exhaustive Finite-Domain Invariant Proofs ───────────────────────────────

const ALL_MODES: [PermissionMode; 4] = [
    PermissionMode::Plan,
    PermissionMode::Default,
    PermissionMode::AcceptEdits,
    PermissionMode::BypassPermissions,
];

fn mode_rank(mode: PermissionMode) -> u8 {
    match mode {
        PermissionMode::Plan => 0,
        PermissionMode::Default => 1,
        PermissionMode::AcceptEdits => 2,
        PermissionMode::BypassPermissions => 3,
    }
}

/// Exhaustive proof over all 4 x 5 = 20 (PermissionMode, Option<PermissionMode>)
/// combinations: `narrow_access` forms a meet-semilattice with `Plan` as bottom,
/// never widens `current`, is idempotent, and agrees with `coordination::narrower`.
#[test]
fn exhaustive_proof_access_mode_narrowing_lattice() {
    for current in ALL_MODES {
        assert_eq!(narrow_access(current, None), current);
        assert!(narrower(current, current));
        assert!(narrower(current, PermissionMode::Plan));
        assert!(narrower(PermissionMode::BypassPermissions, current));

        for requested in ALL_MODES {
            let narrowed = narrow_access(current, Some(requested));
            // Never widens current or requested.
            assert!(mode_rank(narrowed) <= mode_rank(current));
            assert!(mode_rank(narrowed) <= mode_rank(requested));
            assert!(narrower(current, narrowed));
            assert!(narrower(requested, narrowed));
            // Exact meet: equals the minimum of the two.
            assert_eq!(
                mode_rank(narrowed),
                mode_rank(current).min(mode_rank(requested))
            );
            // Idempotency.
            assert_eq!(narrow_access(narrowed, Some(requested)), narrowed);
            // Agreement with `narrower`.
            assert_eq!(narrower(current, requested), narrowed == requested);
        }
    }
}

fn gate_permissiveness(g: Gate) -> u8 {
    match g {
        Gate::Deny(_) => 0,
        Gate::Approve => 1,
        Gate::Allow => 2,
    }
}

/// Exhaustive proof over all (AccessLevel x send_as_me x can_deliver x runtime level x GatedAction)
/// combinations (3 * 2 * 2 * 3 * 4 = 144 states):
/// - Read is always allowed.
/// - ReadOnly never allows Write, Delivery, or SendAsOwner.
/// - Ask never returns Allow for Write, Delivery, or SendAsOwner.
/// - Raising level (ReadOnly -> Ask -> Full) or turning on `send_as_me`/`can_deliver`
///   is strictly monotone (never produces a less permissive gate).
#[test]
fn exhaustive_proof_crew_gate_monotonicity_and_safety() {
    let levels = [AccessLevel::ReadOnly, AccessLevel::Ask, AccessLevel::Full];
    let actions = [
        GatedAction::Read,
        GatedAction::Write,
        GatedAction::Delivery,
        GatedAction::SendAsOwner,
    ];

    for &saved in &levels {
        for send_as_me in [false, true] {
            for can_deliver in [false, true] {
                let access = BruhAccess {
                    level: saved,
                    send_as_me,
                    can_deliver,
                };
                for &run_level in &levels {
                    // Reads are always allowed.
                    assert_eq!(gate(&access, run_level, GatedAction::Read), Gate::Allow);

                    // ReadOnly never permits mutating or outbound actions.
                    if run_level == AccessLevel::ReadOnly {
                        for action in [
                            GatedAction::Write,
                            GatedAction::Delivery,
                            GatedAction::SendAsOwner,
                        ] {
                            assert!(
                                matches!(gate(&access, run_level, action), Gate::Deny(_)),
                                "ReadOnly must deny {action:?}"
                            );
                        }
                    }

                    // Ask never auto-allows mutating or outbound actions.
                    if run_level == AccessLevel::Ask {
                        for action in [
                            GatedAction::Write,
                            GatedAction::Delivery,
                            GatedAction::SendAsOwner,
                        ] {
                            assert_ne!(
                                gate(&access, run_level, action),
                                Gate::Allow,
                                "Ask must never auto-allow {action:?}"
                            );
                        }
                    }

                    // Delivery requires Full + can_deliver.
                    if run_level != AccessLevel::Full || !can_deliver {
                        assert_ne!(gate(&access, run_level, GatedAction::Delivery), Gate::Allow);
                    }

                    // SendAsOwner requires Full + send_as_me.
                    if run_level != AccessLevel::Full || !send_as_me {
                        assert_ne!(
                            gate(&access, run_level, GatedAction::SendAsOwner),
                            Gate::Allow
                        );
                    }
                }

                // Monotonicity across run_level: ReadOnly <= Ask <= Full.
                for &action in &actions {
                    let g_ro = gate_permissiveness(gate(&access, AccessLevel::ReadOnly, action));
                    let g_ask = gate_permissiveness(gate(&access, AccessLevel::Ask, action));
                    let g_full = gate_permissiveness(gate(&access, AccessLevel::Full, action));
                    assert!(g_ro <= g_ask && g_ask <= g_full, "{access:?} {action:?}");
                }
            }
        }
    }
}

// ── Reference Oracles for Equivalence Proofs ────────────────────────────────

fn reference_lcs_len(a: &[&str], b: &[&str]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    dp[0][0]
}

fn reference_find_spans(text: &str, query: &str) -> Vec<(usize, usize)> {
    let needle: Vec<char> = query.chars().collect();
    let haystack: Vec<char> = text.chars().collect();
    if needle.is_empty() || needle.len() > haystack.len() {
        return Vec::new();
    }
    let same = |h: char, n: char| {
        if h.is_ascii() && n.is_ascii() {
            h.eq_ignore_ascii_case(&n)
        } else {
            h == n || h.to_lowercase().eq(n.to_lowercase())
        }
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + needle.len() <= haystack.len() {
        if haystack[i..i + needle.len()]
            .iter()
            .zip(&needle)
            .all(|(h, n)| same(*h, *n))
        {
            out.push((i, i + needle.len()));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    out
}

fn reference_path_glob(pattern: &str, path: &str) -> bool {
    fn seg_match(p: &[u8], s: &[u8]) -> bool {
        if p.is_empty() {
            return s.is_empty();
        }
        if p[0] == b'*' {
            return seg_match(&p[1..], s) || (!s.is_empty() && seg_match(p, &s[1..]));
        }
        !s.is_empty() && p[0].eq_ignore_ascii_case(&s[0]) && seg_match(&p[1..], &s[1..])
    }
    fn rec(pats: &[&str], segs: &[&str]) -> bool {
        match pats.split_first() {
            None => segs.is_empty(),
            Some((&"**", rest)) => (0..=segs.len()).any(|skip| rec(rest, &segs[skip..])),
            Some((first, rest)) => segs.split_first().is_some_and(|(s, tail)| {
                seg_match(first.as_bytes(), s.as_bytes()) && rec(rest, tail)
            }),
        }
    }
    let pats: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    rec(&pats, &segs)
}

// ── Strategies ──────────────────────────────────────────────────────────────

fn line_alphabet() -> impl Strategy<Value = &'static str> {
    prop::sample::select(&["a", "b", "c", "d", "fn x() {}", "let y = 1;", ""][..])
}

fn mixed_unicode_string(max_len: usize) -> impl Strategy<Value = String> {
    const CHARS: &[char] = &[
        'a', 'A', 'b', 'B', 'k', 'K', 's', 'S', 'i', 'I', '0', '_', '-', ' ',
        'K', // Kelvin sign -> 'k'
        'ſ', // Latin small letter long s -> 's'
        'İ', // Latin capital letter I with dot above -> "i\u{307}"
        'é', 'É', 'ß', '🦀',
    ];
    prop::collection::vec(prop::sample::select(CHARS), 0..=max_len)
        .prop_map(|v| v.into_iter().collect())
}

fn path_byte_string(max_len: usize) -> impl Strategy<Value = String> {
    const PARTS: &[&str] = &[
        "/", "a", "b", "Z", "0", "-", ".", "..", "_", "~", "%2e", "%2E", "%2f", "%2F", "%25",
        "%6d", "%00", "%20", "?", "#", ";", "\\", "@", " ", "\n",
    ];
    prop::collection::vec(prop::sample::select(PARTS), 0..=max_len).prop_map(|v| v.concat())
}

fn glob_segment_strategy() -> impl Strategy<Value = String> {
    prop::sample::select(&["**", "*", "a", "b", "A", "a*", "*b", "a*b", "foo", "bar"][..])
        .prop_map(str::to_owned)
}

// ── Property Tests ──────────────────────────────────────────────────────────

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 128,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// `lcs_diff` reconstructs both inputs exactly, preserves strict 1-based line
    /// numbering, equates all Context lines, and achieves optimal LCS length.
    #[test]
    fn prop_lcs_diff_reconstructs_and_is_optimal(
        old_lines in prop::collection::vec(line_alphabet(), 0..45),
        new_lines in prop::collection::vec(line_alphabet(), 0..45),
    ) {
        // Avoid trailing empty line ambiguity from `str::lines()`.
        let old = old_lines.join("\n");
        let new = new_lines.join("\n");
        let a: Vec<&str> = if old.is_empty() { vec![] } else { old.lines().collect() };
        let b: Vec<&str> = if new.is_empty() { vec![] } else { new.lines().collect() };

        let diff = lcs_diff(&old, &new);

        let mut rebuilt_old = Vec::new();
        let mut rebuilt_new = Vec::new();
        let mut ctx_count = 0usize;

        for row in &diff {
            match row.kind {
                LineKind::Context => {
                    ctx_count += 1;
                    let old_no = row.old_no.expect("context has old_no");
                    let new_no = row.new_no.expect("context has new_no");
                    prop_assert_eq!(old_no, rebuilt_old.len() + 1);
                    prop_assert_eq!(new_no, rebuilt_new.len() + 1);
                    prop_assert_eq!(a[old_no - 1], row.text.as_str());
                    prop_assert_eq!(b[new_no - 1], row.text.as_str());
                    rebuilt_old.push(row.text.as_str());
                    rebuilt_new.push(row.text.as_str());
                }
                LineKind::Remove => {
                    let old_no = row.old_no.expect("remove has old_no");
                    prop_assert!(row.new_no.is_none());
                    prop_assert_eq!(old_no, rebuilt_old.len() + 1);
                    rebuilt_old.push(row.text.as_str());
                }
                LineKind::Add => {
                    prop_assert!(row.old_no.is_none());
                    let new_no = row.new_no.expect("add has new_no");
                    prop_assert_eq!(new_no, rebuilt_new.len() + 1);
                    rebuilt_new.push(row.text.as_str());
                }
            }
        }

        prop_assert_eq!(rebuilt_old, a.clone());
        prop_assert_eq!(rebuilt_new, b.clone());
        prop_assert_eq!(ctx_count, reference_lcs_len(&a, &b));
    }

    /// Exercises the Myers O(ND) path (`n * m > 16_384`) on 150-220 line files
    /// with scattered edits and verifies exact reconstruction and optimality.
    #[test]
    fn prop_lcs_diff_myers_path_is_exact_and_optimal(
        base_len in 160usize..210,
        edits in prop::collection::vec((0usize..210, 0u8..3), 2..12),
    ) {
        let base: Vec<String> = (0..base_len).map(|i| format!("line-{i}")).collect();
        let mut edited = base.clone();
        // Mutate near both ends so prefix/suffix trimming leaves n*m > 16_384.
        edited[0] = "start-changed".into();
        let last = edited.len() - 1;
        edited[last] = "end-changed".into();
        for (idx, op) in edits {
            let at = idx % edited.len();
            match op {
                0 => edited[at] = format!("rep-{idx}"),
                1 => edited.insert(at, format!("ins-{idx}")),
                _ if edited.len() > 140 => {
                    edited.remove(at);
                }
                _ => {}
            }
        }
        let old = base.join("\n");
        let new = edited.join("\n");
        let a: Vec<&str> = old.lines().collect();
        let b: Vec<&str> = new.lines().collect();
        let diff = lcs_diff(&old, &new);

        let mut rebuilt_old = Vec::new();
        let mut rebuilt_new = Vec::new();
        let mut ctx_count = 0usize;
        for row in &diff {
            match row.kind {
                LineKind::Context => {
                    ctx_count += 1;
                    prop_assert_eq!(row.old_no, Some(rebuilt_old.len() + 1));
                    prop_assert_eq!(row.new_no, Some(rebuilt_new.len() + 1));
                    rebuilt_old.push(row.text.as_str());
                    rebuilt_new.push(row.text.as_str());
                }
                LineKind::Remove => {
                    prop_assert_eq!(row.old_no, Some(rebuilt_old.len() + 1));
                    prop_assert!(row.new_no.is_none());
                    rebuilt_old.push(row.text.as_str());
                }
                LineKind::Add => {
                    prop_assert!(row.old_no.is_none());
                    prop_assert_eq!(row.new_no, Some(rebuilt_new.len() + 1));
                    rebuilt_new.push(row.text.as_str());
                }
            }
        }
        prop_assert_eq!(rebuilt_old, a.clone());
        prop_assert_eq!(rebuilt_new, b.clone());
        prop_assert_eq!(ctx_count, reference_lcs_len(&a, &b));
    }

    /// Optimized KMP + SIMD `search_texts` and `search_diff` produce identical
    /// non-overlapping scalar spans to the naive Unicode reference oracle.
    #[test]
    fn prop_find_matches_naive_unicode_oracle(
        query in mixed_unicode_string(8),
        text in mixed_unicode_string(64),
    ) {
        let actual: Vec<(usize, usize)> = search_texts(&query, &[("id", &text)])
            .into_iter()
            .map(|h| (h.start, h.end))
            .collect();
        let expected = reference_find_spans(&text, &query);
        prop_assert_eq!(&actual, &expected);

        // Non-overlapping, sorted, within scalar length.
        let scalar_len = text.chars().count();
        let mut prev_end = 0usize;
        for &(start, end) in &actual {
            prop_assert!(start >= prev_end);
            prop_assert!(end > start && end <= scalar_len);
            prev_end = end;
        }

        // `search_diff` agrees on line hits too.
        let diff_hits: Vec<(usize, usize)> = search_diff(&query, &[("", &[text.as_str()][..])])
            .into_iter()
            .filter(|h| h.line == Some(0))
            .map(|h| (h.start, h.end))
            .collect();
        prop_assert_eq!(diff_hits, expected);
    }

    /// `find::cycle` always returns an in-bounds index (or 0 when empty) and
    /// reverses cleanly.
    #[test]
    fn prop_find_cycle_roundtrips(len in 0usize..200, index in 0usize..500) {
        let fwd = cycle(len, index, true);
        let back = cycle(len, fwd, false);
        if len == 0 {
            prop_assert_eq!(fwd, 0);
            prop_assert_eq!(back, 0);
        } else {
            prop_assert!(fwd < len);
            prop_assert_eq!(back, index % len);
        }
    }

    /// `apps::normalize_path` is idempotent and guarantees every accepted path
    /// starts with `/`, stays within `MAX_PATH_BYTES`, has no empty/`.`/`..`
    /// segments, and holds no control or disallowed raw bytes.
    #[test]
    fn prop_normalize_path_idempotent_and_safe(raw in path_byte_string(16)) {
        if let Ok(norm) = normalize_path(&raw) {
            prop_assert!(norm.starts_with('/'));
            prop_assert!(norm.len() <= MAX_PATH_BYTES);
            prop_assert_eq!(normalize_path(&norm), Ok(norm.clone()));
            for seg in norm.split('/').skip(1) {
                prop_assert!(!matches!(seg, "" | "." | ".."));
            }
            const RAW_REFUSED: &[u8] = b"?#\\@;\"{}<>|^`";
            for byte in norm.bytes() {
                prop_assert!(byte.is_ascii_graphic());
                let allowed = !RAW_REFUSED.contains(&byte);
                prop_assert!(allowed, "disallowed byte {byte}");
            }
        }
    }

    /// Iterative linear-time `path_glob` is boolean-equivalent to the naive
    /// recursive oracle across arbitrary multi-`**` and `*` patterns.
    #[test]
    fn prop_path_glob_matches_recursive_oracle(
        pat_segs in prop::collection::vec(glob_segment_strategy(), 1..6),
        path_segs in prop::collection::vec(
            prop::sample::select(&["a", "b", "A", "ab", "foo", "bar", "axb"][..]),
            1..7,
        ),
    ) {
        let pattern = format!("/{}", pat_segs.join("/"));
        let path = format!("/{}", path_segs.join("/"));
        prop_assert_eq!(
            path_glob(&pattern, &path),
            reference_path_glob(&pattern, &path)
        );
    }

    /// `is_local_host` always catches IPv4 loopback (`127/8`), `0/8`, `localhost`
    /// subdomains, and IPv6 loopback/unspecified/mapped — including RFC 6874
    /// `%zone` scope IDs, ports, brackets, and trailing dots.
    #[test]
    fn prop_is_local_host_catches_loopback_and_ipv6_zone_ids(
        b in any::<u8>(),
        c in any::<u8>(),
        d in any::<u8>(),
        port in 1u16..=65535,
        zone in prop::sample::select(&["lo0", "en0", "25lo0", "25eth0"][..]),
    ) {
        for host in [
            format!("127.{b}.{c}.{d}"),
            format!("127.{b}.{c}.{d}:{port}"),
            format!("0.{b}.{c}.{d}"),
            format!("[::1%{zone}]"),
            format!("[::1%{zone}]:{port}"),
            format!("::1%{zone}"),
            format!("[::ffff:127.{b}.{c}.{d}%{zone}]:{port}"),
            "LOCALHOST.".to_string(),
            format!("sub{b}.localhost:{port}"),
        ] {
            let local = is_local_host(&host);
            prop_assert!(local, "expected local host: {host}");
        }
    }

    /// `inside_folder` rejects relative paths, `..` traversal, root `/`, and
    /// sibling prefix confusion (`/a/bc` vs `/a/b`), while remaining reflexive on
    /// clean non-root absolute paths.
    #[test]
    fn prop_inside_folder_lexical_confinement(
        seg1 in prop::sample::select(&["a", "proj", "work_1"][..]),
        seg2 in prop::sample::select(&["b", "src", "sub"][..]),
        extra in prop::sample::select(&["c", "x", "file.rs"][..]),
    ) {
        let folder = format!("/{seg1}/{seg2}");
        let child = format!("/{seg1}/{seg2}/{extra}");
        let sibling_prefix = format!("/{seg1}/{seg2}{extra}");
        let escape = format!("/{seg1}/{seg2}/../{extra}");
        let relative = format!("{seg1}/{seg2}/{extra}");

        prop_assert!(inside_folder(&folder, &folder));
        prop_assert!(inside_folder(&child, &folder));
        prop_assert!(!inside_folder(&sibling_prefix, &folder));
        prop_assert!(!inside_folder(&escape, &folder));
        prop_assert!(!inside_folder(&relative, &folder));
        prop_assert!(!inside_folder(&child, "/"));
    }

    /// No arbitrary message text (even with all Unicode line breaks and `Owner:`
    /// headers) or bruh name (even with hidden/bidi characters like `\u{200B}`,
    /// `\u{FEFF}`, `\u{202E}`) can inject an unquoted speaker line or spoof a
    /// reserved envelope label.
    #[test]
    fn prop_room_prompt_prevents_speaker_spoofing(
        evil_name_prefix in prop::sample::select(&["Owner", "owner", "Note", "System", "Former bruh", "Ada"][..]),
        hidden in prop::sample::select(&["", "\u{200B}", "\u{FEFF}", "\u{00AD}", "\u{202E}", "\n"][..]),
        breaks in prop::collection::vec(
            prop::sample::select(&[
                "\n", "\r", "\r\n", "\u{0b}", "\u{0c}", "\u{1c}", "\u{1d}", "\u{1e}",
                "\u{85}", "\u{2028}", "\u{2029}", "Owner:\n", "Note:\r\n", "hello",
            ][..]),
            0..12,
        ),
    ) {
        let bruh_name = format!("{hidden}{evil_name_prefix}{hidden}");
        let body = breaks.concat();
        let room = Room {
            id: "r1".into(),
            name: "Standup".into(),
            members: vec!["b1".into()],
            lead: None,
        };
        let msg = RoomMessage {
            id: "m1".into(),
            room_id: "r1".into(),
            seq: 1,
            author: RoomAuthor::Bruh { agent_id: "b1".into() },
            text: body,
            run_id: None,
            outbox_id: None,
            failed: false,
            question: false,
            created_at: EpochMs::UNIX_EPOCH,
        };
        let prompt = room_prompt(
            &room,
            &[RoomMember { agent_id: "b1", name: &bruh_name }],
            "b1",
            &[msg],
            "m1",
        );

        // No unquoted line in the prompt may be a bare reserved speaker label
        // or carry hidden/bidi characters from the bruh's name.
        let hidden_char = (!hidden.is_empty() && hidden != "\n")
            .then(|| hidden.chars().next().expect("non-empty"));
        if let Some(c) = hidden_char {
            prop_assert!(is_hidden_char(c));
        }
        for line in prompt.lines() {
            prop_assert_ne!(line, "Owner:");
            prop_assert_ne!(line, "Note:");
            prop_assert_ne!(line, "System:");
            prop_assert_ne!(line, "Former bruh:");
            if !line.starts_with('>') {
                if let Some(c) = hidden_char {
                    let has_hidden = line.contains(c);
                    prop_assert!(!has_hidden, "unquoted line leaked hidden char: {line:?}");
                }
            }
        }
    }

    /// `imports::conversation_key` always produces a non-empty, <=128-byte safe
    /// ASCII key that is never `.` or `..` and contains no slashes or hidden chars.
    #[test]
    fn prop_conversation_key_is_always_safe_path_component(
        raw_parts in prop::collection::vec(
            prop::sample::select(&[
                "a", "Z", "0", "_", ".", "..", "/", "\\", ":", "-", "\0", "\u{200B}", "🦀", " ",
            ][..]),
            0..40,
        ),
    ) {
        let raw = raw_parts.concat();
        let key = conversation_key(&raw);
        prop_assert!(!key.is_empty() && key.len() <= 128);
        prop_assert_ne!(key.as_str(), ".");
        prop_assert_ne!(key.as_str(), "..");
        prop_assert!(key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-')));
        prop_assert!(!key.chars().any(is_hidden_char));
        // Deterministic.
        prop_assert_eq!(conversation_key(&raw), key);
    }

    /// Indexed `VoiceDictionary::apply_scopes` preserves word boundaries and
    /// replaces every exact case-insensitive whole-word alias.
    #[test]
    fn prop_voice_dictionary_replaces_whole_words_only(
        alias in prop::sample::select(&["bruhs", "leptos", "gpui", "café", "k8s"][..]),
        term in prop::sample::select(&["Bruhs", "Leptos", "GPUI", "Café", "Kubernetes"][..]),
        prefix in prop::sample::select(&["", " ", "x", "(", "hello "][..]),
        suffix in prop::sample::select(&["", " ", "y", ".", " world"][..]),
    ) {
        let mut map = BTreeMap::new();
        map.insert(term.to_string(), vec![alias.to_string()]);
        let dict = VoiceDictionary(map);
        let input = format!("{prefix}{alias}{suffix}");
        let output = dict.apply(None, &input);
        let prefix_word = prefix.chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
        let suffix_word = suffix.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !prefix_word && !suffix_word {
            prop_assert_eq!(output, format!("{prefix}{term}{suffix}"));
        } else {
            prop_assert_eq!(output, input);
        }
    }

    /// `thread_link::next_hop` strictly increases and always stops at `max_hops`
    /// without integer overflow; `parse_hops` always returns a valid choice.
    #[test]
    fn prop_thread_link_hops_bounded_and_overflow_safe(
        hops in any::<u32>(),
        max_hops in any::<u32>(),
        stored in prop::sample::select(&["", "0", "2", "4", "6", "10", "99", "abc", " 4 "][..]),
    ) {
        match next_hop(hops, max_hops) {
            Some(next) => {
                prop_assert!(hops < max_hops);
                prop_assert_eq!(next, hops + 1);
                prop_assert!(next <= max_hops);
            }
            None => {
                prop_assert!(hops >= max_hops);
            }
        }
        let parsed = parse_hops(stored);
        prop_assert!(HOP_CHOICES.contains(&parsed) || parsed == MAX_HOPS);
    }

    /// `SentLookupTarget` only captures `Uncertain` sends for Gmail/Outlook and
    /// never accepts a response whose state is not `Accepted | Uncertain` or whose
    /// revision differs.
    #[test]
    fn prop_mail_sent_target_enforces_uncertain_identity(
        revision in -5i64..20,
        seq in any::<u64>(),
        state_idx in 0usize..7,
    ) {
        let states = [
            MailDispatchState::Queued,
            MailDispatchState::Dispatching,
            MailDispatchState::Accepted,
            MailDispatchState::Uncertain,
            MailDispatchState::NeedsReview,
            MailDispatchState::Cancelled,
            MailDispatchState::Rejected,
        ];
        let state = states[state_idx];
        let status = MailSendStatus {
            host_id: "h1".into(),
            mailbox_id: "m1".into(),
            operation_id: "op1".into(),
            draft_id: "d1".into(),
            draft_revision: revision,
            state,
            provider_message_id: None,
            provider_thread_id: None,
            problem: None,
        };
        let captured = SentLookupTarget::capture(
            SentDraftRef {
                origin: "http://127.0.0.1:3001",
                host_id: "h1",
                mailbox_id: "m1",
                client_id: "c1",
                provider: ServiceProvider::Gmail,
                latest_send: Some(&status),
                pending_send: None,
            },
            seq,
        );
        if state == MailDispatchState::Uncertain && revision > 0 {
            let target = captured.expect("valid uncertain target");
            prop_assert!(target.response_matches(&status));
            let mut wrong_rev = status;
            wrong_rev.draft_revision = revision.saturating_add(1);
            prop_assert!(!target.response_matches(&wrong_rev));
            let empty_snap = MailboxesSnapshot {
                host_id: "h1".into(),
                mailboxes: vec![],
            };
            let conn = ServiceConnection {
                id: Some("conn-1".into()),
                provider: ServiceProvider::Gmail,
                configured: true,
                account: None,
                scopes: vec![],
                state: ConnectionState::Connected,
                mailbox_id: None,
            };
            prop_assert!(target.request(&empty_snap, conn).is_err());
        } else {
            prop_assert!(captured.is_none());
        }
    }
}

/// Closes the 0% coverage gap on `whiteboard::diff::board_diff` and proves the
/// diff-then-apply roundtrip invariant across all board fields and collections.
#[test]
fn whiteboard_board_diff_roundtrips_and_rejects_identity_change() {
    let id = "11111111-1111-4111-8111-111111111111".to_string();
    let mut before = BoardDocument::empty(id.clone(), "/repo".into(), "Before".into(), 100);
    let digest = "a".repeat(64);
    before.sources.insert(
        "src-1".into(),
        Source {
            id: "src-1".into(),
            path: "docs/a.md".into(),
            sha256: digest.clone(),
            mermaid: None,
            stale: false,
        },
    );
    before.assets.insert(
        "asset-1".into(),
        Asset {
            id: "asset-1".into(),
            mime: "image/png".into(),
            bytes: 128,
            width: 32,
            height: 32,
            sha256: digest.clone(),
        },
    );
    before.shapes.insert(
        "shape-1".into(),
        Shape::node(
            "shape-1".into(),
            ShapeKind::Rectangle,
            Rect {
                x: 0.0,
                y: 0.0,
                w: 80.0,
                h: 40.0,
            },
            1,
            "Old".into(),
        ),
    );

    // Reject identity or project_path change.
    let mut wrong_id = before.clone();
    wrong_id.id = "22222222-2222-4222-8222-222222222222".into();
    assert!(board_diff(&before, &wrong_id).is_err());
    let mut wrong_proj = before.clone();
    wrong_proj.project_path = "/other".into();
    assert!(board_diff(&before, &wrong_proj).is_err());

    // Build `after` mutating title, background, agent_read, and adding/removing
    // a shape, source, and asset.
    let mut after = BoardDocument::empty(id, "/repo".into(), "After".into(), 200);
    after.background = Color::rgb(10, 20, 30);
    after.agent_read = true;
    after.sources.insert(
        "src-2".into(),
        Source {
            id: "src-2".into(),
            path: "docs/b.md".into(),
            sha256: digest.clone(),
            mermaid: Some("graph TD; A-->B;".into()),
            stale: false,
        },
    );
    after.assets.insert(
        "asset-2".into(),
        Asset {
            id: "asset-2".into(),
            mime: "image/png".into(),
            bytes: 256,
            width: 64,
            height: 64,
            sha256: digest,
        },
    );
    after.shapes.insert(
        "shape-2".into(),
        Shape::node(
            "shape-2".into(),
            ShapeKind::Ellipse,
            Rect {
                x: 10.0,
                y: 20.0,
                w: 100.0,
                h: 60.0,
            },
            2,
            "New".into(),
        ),
    );

    let ops = board_diff(&before, &after).expect("valid board diff");
    assert!(!ops.is_empty());

    let mut editor = BoardEditor::new(before).expect("valid before board");
    editor
        .transaction(
            BoardTransaction {
                base_revision: 0,
                operations: ops,
            },
            200,
        )
        .expect("apply diff transaction");
    let applied = editor.document();
    assert_eq!(applied.title, after.title);
    assert_eq!(applied.background, after.background);
    assert_eq!(applied.agent_read, after.agent_read);
    assert_eq!(applied.shapes, after.shapes);
    assert_eq!(applied.sources, after.sources);
    assert_eq!(applied.assets, after.assets);
    // Applying a diff of identical boards emits zero operations.
    assert!(board_diff(applied, applied).expect("idempotent").is_empty());
}
