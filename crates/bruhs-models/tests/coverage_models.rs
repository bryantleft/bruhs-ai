//! High-signal unit and property tests closing coverage gaps across pure
//! `bruhs-models` modules: webhook security, mobile markdown, delivery writer
//! catalog & options, whiteboard commands, reactive snapshots, syntax
//! highlighting, TeX math rendering, and Mermaid diagram parsing/layout.

use bruhs_models::agent::AgentProvider;
use bruhs_models::delivery::generation::{
    model_options, GenerationOptions, GenerationTarget, OptionKind,
};
use bruhs_models::delivery::writer_catalog::{
    cli_provider, selection, WriterCatalog, WriterChoice, WriterOption,
};
use bruhs_models::delivery::{
    DeliveryOverrides, DeliveryPreferences, GuideModel, MergeMethod, WriterModel, WritingStyle,
};
use bruhs_models::diagram::{render_mermaid_svg, Theme};
use bruhs_models::mobile::{
    mobile_question_markdown, mobile_question_project_link, MobileMarkdownLink, MobileMarkdownNode,
    MobileMarkdownTag,
};
use bruhs_models::reactive::{
    AutomationSetup, BusyPolicy, EventSource, OutboxItem, OutboxKind, ProposalStatus,
    ReactiveAgent, ReactiveChange, ReactiveProposal, ReactiveSnapshot, SourceKind, Subscription,
    SystemDelivery, TaskCheckout, TaskConversation, WebhookDedupe, WebhookSecurity,
    WebhookSignature, WebhookSignatureEncoding, WebhookSigningSecret,
};
use bruhs_models::syntax::{canonical_language, highlight_code, highlight_to_hljs_html, supports};
use bruhs_models::tex_math::{render_tex, render_tex_with_metrics, MathOptions};
use bruhs_models::whiteboard::{
    BoardAction, BoardCommand, BoardDocument, BoardEditor, BoardInput, BoardTool, Rect, Shape,
    ShapeKind,
};
use bruhs_models::workspace_bridge::{
    authorize_life_read, read_finance, read_health, FinanceReadSection, HealthReadSection,
};
use bruhs_models::{
    AgentAccess, AgentDomain, AgentPermissionPolicy, EpochMs, FinanceAccount, FinanceAccountKind,
    FinanceBudget, FinanceTransaction, Habit, Holding, IncomeStream, LifeContext, RecoveryLog,
    SleepLog, WorkoutLog,
};
use proptest::prelude::*;
use std::sync::Arc;

fn pt_config() -> ProptestConfig {
    ProptestConfig {
        cases: 64,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

#[test]
fn webhook_security_validation_and_redaction() {
    let empty = WebhookSecurity::default();
    assert!(empty.is_empty());
    assert!(empty.validate().is_ok());

    let valid = WebhookSecurity {
        signature: Some(WebhookSignature::default()),
        max_delivery_age_minutes: Some(15),
    };
    assert!(!valid.is_empty());
    assert!(valid.validate().is_ok());

    // Boundary ages: 0 and 1441 rejected; 1 and 1440 accepted.
    assert!(WebhookSecurity {
        signature: None,
        max_delivery_age_minutes: Some(0),
    }
    .validate()
    .is_err());
    assert!(WebhookSecurity {
        signature: None,
        max_delivery_age_minutes: Some(1441),
    }
    .validate()
    .is_err());
    assert!(WebhookSecurity {
        signature: None,
        max_delivery_age_minutes: Some(1),
    }
    .validate()
    .is_ok());
    assert!(WebhookSecurity {
        signature: None,
        max_delivery_age_minutes: Some(1440),
    }
    .validate()
    .is_ok());

    // Reserved & malformed signature headers rejected.
    for bad_header in [
        "",
        "Authorization",
        "proxy-authorization",
        "Cookie",
        "x-event-id",
        "X-GitHub-Delivery",
        "bad header",
        "bad:header",
        &"a".repeat(257),
    ] {
        let sec = WebhookSecurity {
            signature: Some(WebhookSignature {
                header: bad_header.into(),
                encoding: WebhookSignatureEncoding::Base64,
                prefix: String::new(),
            }),
            max_delivery_age_minutes: None,
        };
        assert!(sec.validate().is_err(), "header {bad_header:?} should fail");
    }

    // Bad prefixes rejected.
    for bad_prefix in ["line\nbreak", "\x7fdel", &"x".repeat(257)] {
        let sec = WebhookSecurity {
            signature: Some(WebhookSignature {
                header: "x-sig".into(),
                encoding: WebhookSignatureEncoding::Hex,
                prefix: bad_prefix.into(),
            }),
            max_delivery_age_minutes: None,
        };
        assert!(sec.validate().is_err(), "prefix {bad_prefix:?} should fail");
    }

    // Signing secret validation + redacted Debug.
    assert!(WebhookSigningSecret("   ".into()).validate().is_err());
    assert!(WebhookSigningSecret("x".repeat(8193)).validate().is_err());
    let secret = WebhookSigningSecret("whsec_super_sensitive_12345".into());
    assert!(secret.validate().is_ok());
    assert_eq!(format!("{secret:?}"), "[redacted]");
}

proptest! {
    #![proptest_config(pt_config())]

    #[test]
    fn prop_webhook_signing_secret_debug_always_redacted(s in ".*") {
        let secret = WebhookSigningSecret(s);
        prop_assert_eq!(format!("{secret:?}"), "[redacted]");
    }
}

#[test]
fn mobile_markdown_parses_all_supported_blocks_and_project_links() {
    // Plain unstyled paragraph returns None.
    assert_eq!(mobile_question_markdown("plain text only"), None);

    let md = "\
# Heading

> Quoted **bold** *italic* ~~strike~~ `code`

1. First
2. Second

- Bullet

| ColA | ColB |
| ---- | ---- |
| 1    | 2    |

```rust
let x = 1;
```

---

<span>raw html</span>  \nline2

[Web](https://example.com/path)
[File](file://localhost/src/main.rs#L42)
[File2](file:///src/lib.rs#10)
[ZeroLine](src/zero.rs#L0)
[BadSpace](https://example.com/a%20b)
[BadCtl](src/%00evil.rs)
[BadTilde](~/secret)
[BadSlash](//host/share)
[BadColon](javascript:alert(1))
[BadBackslash](src\\main.rs)
[TooLong](https://example.com/"
        .to_owned()
        + &"a".repeat(2050)
        + ")";

    let nodes = mobile_question_markdown(&md).expect("styled markdown");
    assert!(!nodes.is_empty());

    fn collect_links(nodes: &[MobileMarkdownNode], out: &mut Vec<MobileMarkdownLink>) {
        for node in nodes {
            if let MobileMarkdownNode::Element {
                tag,
                children,
                target,
                ..
            } = node
            {
                if *tag == MobileMarkdownTag::Link {
                    if let Some(t) = target {
                        out.push(t.clone());
                    }
                }
                collect_links(children, out);
            }
        }
    }
    let mut links = Vec::new();
    collect_links(&nodes, &mut links);
    assert!(links.iter().any(
        |l| matches!(l, MobileMarkdownLink::Web { url } if url == "https://example.com/path")
    ));

    let project_ids: Vec<&str> = links
        .iter()
        .filter_map(|l| match l {
            MobileMarkdownLink::Project { id } => Some(id.as_str()),
            MobileMarkdownLink::Web { .. } => None,
        })
        .collect();
    assert!(!project_ids.is_empty());

    let resolved = mobile_question_project_link(&md, project_ids[0]).expect("resolve first link");
    assert_eq!(resolved.path, "/src/main.rs");
    assert_eq!(resolved.line, Some(42));
    assert_eq!(mobile_question_project_link(&md, "nonexistent-id"), None);

    // Depth limit & event limit both fail closed (None).
    let deep = "> ".repeat(24) + "deep";
    assert_eq!(mobile_question_markdown(&deep), None);
    let huge = "`a` ".repeat(400);
    assert_eq!(mobile_question_markdown(&huge), None);
}

proptest! {
    #![proptest_config(pt_config())]

    #[test]
    fn prop_mobile_markdown_never_panics_and_never_emits_non_http_web_links(
        input in "[a-zA-Z0-9 #*_`\\[\\]()/\\\\:>~?\\-\n.]{0,200}"
    ) {
        if let Some(nodes) = mobile_question_markdown(&input) {
            fn check_links(nodes: &[MobileMarkdownNode]) -> bool {
                for node in nodes {
                    if let MobileMarkdownNode::Element { children, target, .. } = node {
                        if let Some(MobileMarkdownLink::Web { url }) = target {
                            let lower = url.to_ascii_lowercase();
                            if !(lower.starts_with("https://") || lower.starts_with("http://")) {
                                return false;
                            }
                        }
                        if !check_links(children) {
                            return false;
                        }
                    }
                }
                true
            }
            prop_assert!(check_links(&nodes));
        }
    }
}

#[test]
fn delivery_generation_and_writer_catalog_full_lifecycle() {
    for kind in [
        OptionKind::Effort,
        OptionKind::ServiceTier,
        OptionKind::CyberAccessProgram,
        OptionKind::ContextWindow,
        OptionKind::FastMode,
        OptionKind::Ultracode,
        OptionKind::Thinking,
    ] {
        assert!(!kind.key().is_empty());
        let wo = WriterOption {
            kind,
            default: "on".into(),
            choices: vec![
                WriterChoice::new("on", "On"),
                WriterChoice::new("off", "Off"),
            ],
        };
        assert!(!wo.label().is_empty());
        assert!(wo.accepts("on"));
        assert!(!wo.accepts("invalid"));
    }

    for model in [
        "gpt-6.1-sol",
        "gpt-6-luna",
        "gpt-5.5",
        "gpt-5.4",
        "gpt-5.3-codex",
        "claude-fable-5",
        "claude-opus-4-8",
        "claude-sonnet-4-6",
        "claude-haiku-4-5",
    ] {
        let opts = model_options(model);
        assert!(!opts.is_empty(), "{model} should have options");
        let mut gen = GenerationOptions::default();
        assert!(gen.is_empty());
        assert!(gen.valid_for(model));
        for opt in &opts {
            assert_eq!(gen.effective(opt), opt.default);
            assert_eq!(gen.value(model, opt.kind), Some(opt.default));
            assert!(!gen.set(opt, "__nonexistent__"));
            let (choice_id, _) = opt.choices[0];
            assert!(gen.set(opt, choice_id));
            assert_eq!(gen.configured(opt.kind), Some(choice_id));
        }
        assert!(gen.valid_for(model));
        gen.clear(opts[0].kind);
    }
    assert!(model_options("unknown-model").is_empty());

    let catalog = WriterCatalog::saved_model_metadata();
    assert!(!catalog.models.is_empty());
    let first = &catalog.models[0];
    assert!(catalog.model(&first.id).is_some());
    let resolved = first
        .resolve(&GenerationOptions::default())
        .expect("default resolve");
    assert_eq!(resolved.is_empty(), first.options.is_empty());

    // Invalid saved option causes resolve() to return None.
    let mut bad = GenerationOptions::default();
    let fake_opt = WriterOption {
        kind: OptionKind::CyberAccessProgram,
        default: "on".into(),
        choices: vec![WriterChoice::new("on", "On")],
    };
    assert!(!bad.set_choice(&fake_opt, "nope"));
    assert!(bad.set_choice(&fake_opt, "on"));
    if !first
        .options
        .iter()
        .any(|o| o.kind == OptionKind::CyberAccessProgram)
    {
        assert!(first.resolve(&bad).is_none());
    }

    // GenerationTarget::selection
    let mut prefs = DeliveryPreferences {
        review_guides_enabled: false,
        review_guide_model: GuideModel::default(),
        review_guide_instructions: String::new(),
        writer_model: WriterModel::default(),
        writing_style: WritingStyle::default(),
        writer_instructions: String::new(),
        merge_method: MergeMethod::Squash,
        follow_templates: false,
        remove_agent_credits: false,
        overrides: DeliveryOverrides::default(),
    };
    assert!(GenerationTarget::Writer.selection(&prefs).is_none());
    assert!(GenerationTarget::ReviewGuide.selection(&prefs).is_none());
    prefs.writer_model = WriterModel::Separate {
        model: "claude-opus-4-8".into(),
        options: GenerationOptions::default(),
    };
    prefs.review_guide_model = GuideModel::Separate {
        model: "gpt-6.1-sol".into(),
        options: GenerationOptions::default(),
    };
    assert_eq!(
        GenerationTarget::Writer.selection(&prefs).map(|(m, _)| m),
        Some("claude-opus-4-8")
    );
    assert_eq!(
        GenerationTarget::ReviewGuide
            .selection(&prefs)
            .map(|(m, _)| m),
        Some("gpt-6.1-sol")
    );

    // selection() and cli_provider()
    assert_eq!(
        selection(AgentProvider::Claude, "claude-opus-4-8").as_deref(),
        Some("claude-opus-4-8")
    );
    assert_eq!(
        selection(AgentProvider::Claude, "custom-model").as_deref(),
        Some("claude/custom-model")
    );
    assert_eq!(
        selection(AgentProvider::Codex, "custom-codex").as_deref(),
        Some("codex/custom-codex")
    );
    assert_eq!(selection(AgentProvider::Antigravity, "anything"), None);
    assert_eq!(cli_provider("claude-opus-4-8"), Some(AgentProvider::Claude));
    assert_eq!(
        cli_provider("claude/custom-model"),
        Some(AgentProvider::Claude)
    );
    assert_eq!(
        cli_provider("codex/custom-codex"),
        Some(AgentProvider::Codex)
    );
    assert_eq!(cli_provider("not valid model!"), None);
}

#[test]
fn whiteboard_commands_cover_all_actions_and_labels() {
    let commands: Vec<BoardCommand> = BoardCommand::all().collect();
    assert_eq!(
        commands.len(),
        BoardTool::ALL.len() + BoardAction::ALL.len()
    );
    for cmd in &commands {
        assert!(!cmd.label().is_empty());
    }

    let mut doc = BoardDocument::empty(
        "11111111-1111-4111-8111-111111111111".into(),
        "/repo".into(),
        "Board".into(),
        10,
    );
    for (idx, id) in [(0u32, "s1"), (1, "s2"), (2, "s3")] {
        doc.shapes.insert(
            id.into(),
            Shape::node(
                id.into(),
                ShapeKind::Rectangle,
                Rect {
                    x: f64::from(idx) * 120.0,
                    y: f64::from(idx) * 80.0,
                    w: 80.0,
                    h: 40.0,
                },
                i64::from(idx) + 1,
                id.into(),
            ),
        );
    }
    let editor = BoardEditor::new(doc).expect("valid board");
    let mut input = BoardInput::new(editor);
    let mut now = 100i64;
    let mut handled_count = 0usize;
    let mut platform_count = 0usize;
    assert!(BoardAction::SelectAll
        .apply(&mut input, now)
        .expect("select all"));
    for action in BoardAction::ALL {
        now += 1;
        if matches!(
            action,
            BoardAction::Group | BoardAction::Ungroup | BoardAction::Delete
        ) {
            let _ = BoardAction::SelectAll.apply(&mut input, now);
            now += 1;
        }
        let handled = action.apply(&mut input, now).expect("apply action");
        if handled {
            handled_count += 1;
        } else {
            platform_count += 1;
        }
        if action == BoardAction::Delete {
            let _ = BoardAction::Undo.apply(&mut input, now + 1);
            now += 2;
        }
    }
    assert!(handled_count > 10);
    assert!(platform_count > 10);
}

#[test]
fn reactive_models_task_conversation_checkout_and_snapshot_redaction() {
    for conv in TaskConversation::ALL {
        assert!(!conv.key().is_empty());
        assert!(!conv.label().is_empty());
        assert_eq!(conv.is_agent(), conv == TaskConversation::Agent);
        assert_eq!(
            conv.has_destination(),
            matches!(
                conv,
                TaskConversation::Continue | TaskConversation::FreshSession
            )
        );
    }

    assert!(TaskCheckout::Project.is_project());
    assert!(TaskCheckout::Project.validate().is_ok());
    assert!(!TaskCheckout::Existing {
        path: "/repo".into()
    }
    .is_project());
    assert!(TaskCheckout::Existing {
        path: "/repo".into()
    }
    .validate()
    .is_ok());
    assert!(TaskCheckout::Existing { path: "  ".into() }
        .validate()
        .is_err());
    assert!(TaskCheckout::Existing {
        path: "/a\0b".into()
    }
    .validate()
    .is_err());
    assert!(TaskCheckout::Worktree {
        base_branch: "main".into(),
        start_from_remote: true,
    }
    .validate()
    .is_ok());
    assert!(TaskCheckout::Worktree {
        base_branch: "bad..branch".into(),
        start_from_remote: false,
    }
    .validate()
    .is_err());

    let mk_agent = |memory: &str| ReactiveAgent {
        id: "a1".into(),
        name: "Agent".into(),
        instructions: "Help".into(),
        memory: memory.into(),
        model: "claude-opus-4-8".into(),
        project_path: "/repo".into(),
        enabled: true,
    };
    let mk_auto = || {
        Box::new(AutomationSetup {
            agent: mk_agent("auto secret memory"),
            source: EventSource {
                id: "s1".into(),
                name: "Src".into(),
                enabled: true,
                kind: SourceKind::Webhook,
            },
            subscription: Subscription {
                id: "sub1".into(),
                source_id: "s1".into(),
                agent_id: "a1".into(),
                instructions: "Run".into(),
                enabled: true,
                auto_run: false,
                debounce_ms: 0,
                throttle_ms: 0,
                webhook_filters: vec![],
                webhook_prompt: None,
                webhook_security: WebhookSecurity::default(),
                webhook_dedupe: WebhookDedupe::default(),
                task_title: None,
                task_conversation: TaskConversation::Agent,
                task_checkout: TaskCheckout::Project,
                on_busy: BusyPolicy::default(),
            },
        })
    };

    let snapshot = ReactiveSnapshot {
        agents: vec![mk_agent("private agent memory")],
        proposals: vec![
            ReactiveProposal {
                id: "p1".into(),
                change: ReactiveChange::SetMemory {
                    agent_id: "a1".into(),
                    memory: "proposed memory".into(),
                },
                status: ProposalStatus::Pending,
                created_at: EpochMs::saturating_from_i64(1),
            },
            ReactiveProposal {
                id: "p2".into(),
                change: ReactiveChange::SaveAgent {
                    agent: mk_agent("saved agent memory"),
                },
                status: ProposalStatus::Pending,
                created_at: EpochMs::saturating_from_i64(2),
            },
            ReactiveProposal {
                id: "p3".into(),
                change: ReactiveChange::SaveAutomation {
                    automation: mk_auto(),
                },
                status: ProposalStatus::Pending,
                created_at: EpochMs::saturating_from_i64(3),
            },
            ReactiveProposal {
                id: "p4".into(),
                change: ReactiveChange::DeleteAgent { id: "a1".into() },
                status: ProposalStatus::Pending,
                created_at: EpochMs::saturating_from_i64(4),
            },
        ],
        outbox: vec![OutboxItem {
            id: "o1".into(),
            agent_id: "a1".into(),
            run_id: "r1".into(),
            kind: OutboxKind::Notify,
            title: "Done".into(),
            message: "Summary".into(),
            created_at: EpochMs::saturating_from_i64(1),
            read_at: None,
            resolved_at: None,
            answer: None,
            system: SystemDelivery::NotRequested,
            approval: None,
        }],
        ..ReactiveSnapshot::default()
    };
    assert_eq!(snapshot.unread_count(), 1);
    let scrubbed = snapshot.without_owner_details();
    assert!(scrubbed.agents[0].memory.is_empty());
    for proposal in &scrubbed.proposals {
        match &proposal.change {
            ReactiveChange::SetMemory { memory, .. } => assert!(memory.is_empty()),
            ReactiveChange::SaveAgent { agent } => assert!(agent.memory.is_empty()),
            ReactiveChange::SaveAutomation { automation } => {
                assert!(automation.agent.memory.is_empty());
            }
            _ => {}
        }
    }
}

#[test]
fn syntax_highlighter_covers_all_specs_and_languages() {
    let samples: &[(&str, &str)] = &[
        (
            "diff",
            "--- a/file.rs\n+++ b/file.rs\n@@ -1,2 +1,2 @@\n-old\n+new\n ctx\n",
        ),
        (
            "markdown",
            "# Title\n\n> quote **bold** *em* `code` [link](https://x)\n- item\n```rs\nfn a(){}\n```\n",
        ),
        (
            "html",
            "<!DOCTYPE html><!-- cmt --><div class=\"a\" id='b' data-x=1>&amp;<script>let x = 1;</script></div>",
        ),
        (
            "xml",
            "<?xml version=\"1.0\"?><root attr=\"v\"><!-- comment --><child/></root>",
        ),
        (
            "css",
            "/* cmt */ @media screen { .btn:hover > #id { color: #ff00aa; width: 10px; content: \"ok\"; } }",
        ),
        ("scss", "// line\n$primary: #123456;\n.box { color: $primary; }\n"),
        (
            "yaml",
            "# comment\nkey: \"value\"\nnum: 42\nflag: true\nlist:\n  - 'item'\n  - null\n",
        ),
        (
            "toml",
            "# comment\n[section.sub]\nkey = \"val\"\nnum = 1_000\nflag = true\ndate = 2026-01-01\n",
        ),
        (
            "dockerfile",
            "# base\nFROM rust:1.80 AS builder\nENV RUST_LOG=info\nRUN echo \"hi\" && ls\nCOPY . /app\n",
        ),
        (
            "asm",
            "; comment\nsection .text\nglobal _start\n_start:\n    mov rax, 0x3c\n    syscall ; exit\n",
        ),
        (
            "rust",
            "// cmt\n/* multi\nline */ pub fn main() -> Result<(), i32> { let s = r#\"raw\"#; let n = 0x2a; Ok(()) }\n",
        ),
        (
            "typescript",
            "// ts\nexport interface Foo<T> { bar: number; }\nconst f = (x: string) => `hi ${x}`;\n",
        ),
        (
            "python",
            "# py\n\"\"\"doc\"\"\"\n@dec\ndef foo(x: int = 42) -> bool:\n    return True and f\"val={x}\"\n",
        ),
        (
            "bash",
            "#!/usr/bin/env bash\n# cmt\nFOO=\"bar $HOME\"\nif [ -n \"$FOO\" ]; then echo 'ok'; fi\n",
        ),
        (
            "sql",
            "-- comment\nSELECT count(*) AS total FROM users WHERE id >= 10 AND name = 'alice';\n",
        ),
        ("json", "{\"a\": 1, \"b\": true, \"c\": null, \"d\": [\"x\"]}"),
        ("go", "// go\npackage main\nfunc main() { s := `raw`; _ = 3.14 }\n"),
        ("c", "#include <stdio.h>\n/* c */ int main(void) { return 0; }\n"),
        ("cpp", "template<typename T> class Box { public: T v = nullptr; };"),
        ("java", "@Override public class App { static final int N = 1; }"),
        ("csharp", "public record Item(string Name); // c#"),
        ("ruby", "# rb\nclass Foo; def bar; :sym; end; end\n"),
        ("lua", "--[[ block ]] local function f(x) return x + 1 end"),
        ("haskell", "-- hs\ndata Maybe a = Nothing | Just a deriving (Eq)\n"),
        ("elixir", "# ex\ndefmodule M do def f(x), do: {:ok, x} end\n"),
        ("zig", "const std = @import(\"std\"); pub fn main() void {}"),
        ("swift", "struct S { let x: Int = 1 }"),
        ("kotlin", "data class K(val x: Int)"),
        ("scala", "case class S(x: Int)"),
        ("dart", "final class D { const D(); }"),
        ("php", "<?php $x = 'hi'; echo $x; ?>"),
        ("powershell", "# ps\n$x = \"hello\"; Write-Host $x\n"),
        ("graphql", "# gql\ntype Query { user(id: ID!): String }"),
        ("r", "# r\nf <- function(x) { return(TRUE) }"),
        ("jsx", "const el = <Button onClick={() => 1}>Hi</Button>;"),
        ("tsx", "const el: JSX.Element = <App count={1} />;"),
        ("vue", "<template><div>{{ msg }}</div></template>"),
        ("svelte", "<script>let x = 1;</script><p>{x}</p>"),
    ];

    for (lang, code) in samples {
        assert!(supports(lang), "expected support for {lang}");
        assert!(canonical_language(lang).is_some());
        let html = highlight_to_hljs_html(lang, code).expect("highlight html");
        assert!(!html.is_empty(), "empty html for {lang}");
    }
    assert!(!supports("not-a-real-lang-xyz"));
    assert_eq!(highlight_to_hljs_html("not-a-real-lang-xyz", "abc"), None);
}

proptest! {
    #![proptest_config(pt_config())]

    #[test]
    fn prop_syntax_highlight_valid_utf8_bounds_and_html_escaping(
        lang_idx in 0usize..10,
        code in "[a-zA-Z0-9 _'\"`<>&/\\\\#;:\\-=+*(){}\\[\\]\n\téλ]{0,120}",
    ) {
        let langs = ["rust", "python", "html", "css", "yaml", "toml", "diff", "markdown", "dockerfile", "asm"];
        let lang = langs[lang_idx];
        let mut tokens = Vec::new();
        highlight_code(lang, &code, 0, &mut tokens);
        for (range, _) in &tokens {
            prop_assert!(range.start <= range.end);
            prop_assert!(range.end <= code.len());
            prop_assert!(code.is_char_boundary(range.start));
            prop_assert!(code.is_char_boundary(range.end));
        }
        let html = highlight_to_hljs_html(lang, &code).expect("supported lang");
        prop_assert!(!html.contains("<script"));
    }
}

#[test]
fn tex_math_renders_rich_expressions_and_handles_errors() {
    let display = MathOptions {
        font_size: 16.0,
        display: true,
    };
    let inline = MathOptions {
        font_size: 14.0,
        display: false,
    };

    assert!(render_tex("   ", &display).is_err());

    for expr in [
        r"\frac{-b \pm \sqrt[3]{b^2 - 4ac}}{2a}",
        r"\sum_{i=1}^{n} \int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}",
        r"\left( \begin{pmatrix} a & b \\ c & d \end{pmatrix} \right)",
        r"\begin{cases} x^2 & x \ge 0 \\ -x & x < 0 \end{cases}",
        r"\begin{aligned} a &= b + c \\ d &= e \cdot f \end{aligned}",
        r"\mathbb{R} \cup \mathcal{F} \cap \mathbf{v} + \mathrm{sin}(\theta) + \mathsf{A} + \mathtt{B} + \mathfrak{g}",
        r"\hat{x} + \bar{y} + \tilde{z} + \vec{v} + \dot{q} + \ddot{q} + \overline{AB} + \underline{CD}",
        r"\binom{n}{k} = \frac{n!}{k!(n-k)!} \quad \text{for } 0 \le k \le n",
        r"\alpha \beta \gamma \delta \epsilon \varepsilon \zeta \eta \theta \vartheta \iota \kappa \lambda \mu \nu \xi \pi \rho \sigma \tau \upsilon \phi \varphi \chi \psi \omega",
        r"\Gamma \Delta \Theta \Lambda \Xi \Pi \Sigma \Upsilon \Phi \Psi \Omega \infty \partial \nabla \forall \exists \emptyset \approx \neq \equiv \rightarrow \Rightarrow \leftrightarrow",
        r"\lim_{x \to 0} \prod_{k=1}^{m} \left[ \frac{1}{k} \right]",
    ] {
        let d = render_tex_with_metrics(expr, &display).expect("display tex");
        assert!(d.svg.starts_with("<svg ") && d.svg.ends_with("</svg>"));
        assert!(d.width.is_finite() && d.width > 0.0);
        assert!(d.height.is_finite() && d.height > 0.0);

        let i = render_tex_with_metrics(expr, &inline).expect("inline tex");
        assert!(i.svg.starts_with("<svg ") && i.svg.ends_with("</svg>"));
    }
}

#[test]
fn mermaid_renders_all_diagram_families() {
    let dark_theme = Theme::bruhs_dark();
    assert!(render_mermaid_svg("", &dark_theme).is_err());
    assert!(render_mermaid_svg("unknownDiagram\n  a --> b", &dark_theme).is_err());

    let diagrams = [
        "---\ntitle: Flow\n---\nflowchart LR\n  %% comment\n  subgraph S [Group]\n    A[Box] --> B(Round)\n    B -. dotted .-> C{Decision}\n    C ==> D([Stadium])\n    D --- E[(DB)]\n    E --> F((Circle))\n  end\n  style A fill:#f9f,stroke:#333\n",
        "graph RL\n  X --> Y\n",
        "graph BT\n  X --> Y\n",
        "sequenceDiagram\n  participant A as Alice\n  actor B as Bob\n  A->>+B: Hello\n  Note right of B: Thinking\n  alt ok\n    B-->>-A: World\n  else err\n    B-xA: Fail\n  end\n  loop Retry\n    A->>B: Ping\n  end\n",
        "stateDiagram-v2\n  [*] --> Idle\n  Idle --> Running: start\n  Running --> [*]\n",
        "classDiagram\n  class Animal {\n    +String name\n    +speak()\n  }\n  Animal <|-- Dog\n",
        "erDiagram\n  USER ||--o{ ORDER : places\n  ORDER ||--|{ LINE-ITEM : contains\n",
        "pie showData\n  title Pets\n  \"Dogs\" : 60\n  \"Cats\" : 40\n",
        "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section Build\n  Design :a1, 2026-01-01, 5d\n  Ship :after a1, 3d\n",
        "timeline\n  title History\n  2024 : Launch\n  2025 : Scale\n",
        "mindmap\n  root((Central))\n    Branch A\n      Leaf 1\n    Branch B\n",
    ];

    for (idx, src) in diagrams.iter().enumerate() {
        let dark = render_mermaid_svg(src, &dark_theme)
            .unwrap_or_else(|e| panic!("diagram {idx} dark: {e}"));
        assert!(dark.contains("<svg"), "diagram {idx} should emit svg");
    }
}

#[test]
fn workspace_bridge_life_enforces_opt_in_and_exact_amount_redaction() {
    let mut policy = AgentPermissionPolicy::default();
    policy.set(AgentDomain::Finance, AgentAccess::Read, true);
    policy.set(AgentDomain::Health, AgentAccess::Read, true);

    let mut life = LifeContext::default();
    life.finance.accounts.push(FinanceAccount {
        id: "acc-1".into(),
        name: "Checking".into(),
        kind: FinanceAccountKind::Checking,
        balance_minor: 9_007_199_254_740_993,
        currency: "USD".into(),
        institution: Some("Bank".into()),
        updated_at_ms: 100,
    });
    life.finance.transactions.push(Arc::new(FinanceTransaction {
        id: "tx-1".into(),
        account_id: Some("acc-1".into()),
        merchant: "Coffee".into(),
        category: "Food".into(),
        amount_minor: -550,
        currency: "USD".into(),
        occurred_at_ms: 200,
        note: Some("TOP_SECRET_NOTE".into()),
    }));
    life.finance.budgets.push(FinanceBudget {
        id: "b-1".into(),
        category: "Food".into(),
        monthly_limit_minor: 50_000,
        currency: "USD".into(),
        alert_percent: 80,
        enabled: true,
    });
    life.finance.income_streams.push(IncomeStream {
        id: "inc-1".into(),
        name: "Salary".into(),
        expected_monthly_minor: 800_000,
        currency: "USD".into(),
        active: true,
    });
    life.finance.holdings.push(Holding {
        id: "h-1".into(),
        account_id: Some("acc-1".into()),
        symbol: "VTI".into(),
        name: "Total Market".into(),
        quantity: 12.5,
        current_value_minor: 350_000,
        currency: "USD".into(),
        cost_basis_minor: Some(300_000),
        updated_at_ms: 300,
    });
    life.health
        .workouts
        .push(WorkoutLog::manual("Run", 30, 100));
    life.health.sleep.push(SleepLog::manual(480, 90, 200));
    life.health.recovery.push(RecoveryLog::manual(85, 300));
    life.health.habits.push(Habit::weekly("Read", 5));

    // Opt-in disabled -> both Finance and Health fail closed.
    assert!(read_finance(&policy, &life, FinanceReadSection::Accounts, "", 0).is_err());
    assert!(read_health(&policy, &life, HealthReadSection::Workouts, "", 0).is_err());
    assert!(authorize_life_read(&policy, &life, AgentDomain::Calendar, "", 0).is_err());

    // Enable opt-in without exact amounts: amounts omitted, notes never leaked.
    life.finance.privacy.allow_agent_context = true;
    life.health.privacy.allow_agent_context = true;
    assert!(authorize_life_read(&policy, &life, AgentDomain::Finance, "", usize::MAX).is_err());

    for section in [
        FinanceReadSection::Accounts,
        FinanceReadSection::Transactions,
        FinanceReadSection::Budgets,
        FinanceReadSection::IncomeStreams,
        FinanceReadSection::Holdings,
    ] {
        let page = read_finance(&policy, &life, section, "", 0).expect("redacted finance");
        assert_eq!(page["amounts_redacted"], true);
        let serialized = page.to_string();
        assert!(!serialized.contains("TOP_SECRET_NOTE"));
        assert!(!serialized.contains("9007199254740993"));
        assert!(!serialized.contains("balance_minor"));
        assert!(!serialized.contains("amount_minor"));
    }

    // Enable exact amounts: > 2^53 balance survives intact as string.
    life.finance.privacy.reveal_exact_amounts_to_agent = true;
    for section in [
        FinanceReadSection::Accounts,
        FinanceReadSection::Transactions,
        FinanceReadSection::Budgets,
        FinanceReadSection::IncomeStreams,
        FinanceReadSection::Holdings,
    ] {
        let page = read_finance(&policy, &life, section, "", 0).expect("exact finance");
        assert_eq!(page["amounts_redacted"], false);
        assert!(!page.to_string().contains("TOP_SECRET_NOTE"));
    }
    let acc_page = read_finance(&policy, &life, FinanceReadSection::Accounts, "checking", 0)
        .expect("filtered accounts");
    assert!(acc_page.to_string().contains("9007199254740993"));

    // Non-finite holding quantity fails serialization cleanly.
    life.finance.holdings[0].quantity = f64::NAN;
    assert!(read_finance(&policy, &life, FinanceReadSection::Holdings, "", 0).is_err());

    // Health sections all project cleanly.
    for section in [
        HealthReadSection::Workouts,
        HealthReadSection::Sleep,
        HealthReadSection::Recovery,
        HealthReadSection::Habits,
    ] {
        let page = read_health(&policy, &life, section, "", 0).expect("health section");
        assert_eq!(page["source"], "live_workspace");
    }
}
