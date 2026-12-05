//! Exercise built-in headless providers through the same public turn API.
#![cfg(unix)]

use bruhs_core::{
    AgentOrchestrator, AgentTurn, BackgroundTaskRegistry, OrchestratorEvent, QueryEvent,
};
use bruhs_models::{
    agent::{AgentProvider, PermissionMode},
    ids::ThreadId,
    thread_link::ThreadAccess,
};
use futures_util::StreamExt;
use std::{
    fs, os::unix::fs::PermissionsExt, path::Path, process::Command, sync::Arc, time::Duration,
};

const FIXTURE_ROOT: &str = "BRUHS_PROVIDER_DISPATCH_FIXTURE";
const SESSION: &str = "fixture-session";
const ANSWER: &str = "fixture answer";
const MESSAGE_STREAM: &str = r#"{"type":"system","subtype":"init","session_id":"fixture-session"}
{"type":"assistant","message":{"content":[{"type":"text","text":"fixture answer"}]}}
{"type":"result","subtype":"success","session_id":"fixture-session","result":"fixture answer"}"#;
const AGY_STREAM: &str = r#"{"event":"init","conversation_id":"fixture-session"}
{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"fixture answer"}}
{"event":"result","result":{"conversation_id":"fixture-session","status":"SUCCESS","response":"fixture answer"}}"#;
const OPENCODE_STREAM: &str = r#"{"type":"text","sessionID":"fixture-session","part":{"id":"1","text":"fixture answer"}}
{"type":"step_finish","sessionID":"fixture-session","part":{"reason":"stop"}}"#;

struct Fixture {
    provider: AgentProvider,
    executable_env: &'static str,
    resume_arg: &'static str,
    stream: &'static str,
}

const FIXTURES: [Fixture; 4] = [
    Fixture {
        provider: AgentProvider::Cursor,
        executable_env: "BRUHS_CURSOR_BIN",
        resume_arg: "--resume=fixture-session",
        stream: MESSAGE_STREAM,
    },
    Fixture {
        provider: AgentProvider::Antigravity,
        executable_env: "BRUHS_ANTIGRAVITY_BIN",
        resume_arg: "--conversation=fixture-session",
        stream: AGY_STREAM,
    },
    Fixture {
        provider: AgentProvider::Grok,
        executable_env: "BRUHS_GROK_BIN",
        resume_arg: "--resume=fixture-session",
        stream: MESSAGE_STREAM,
    },
    Fixture {
        provider: AgentProvider::OpenCode,
        executable_env: "BRUHS_OPENCODE_BIN",
        resume_arg: "--session=fixture-session",
        stream: OPENCODE_STREAM,
    },
];

#[test]
fn builtin_headless_providers_stream_and_resume_through_the_turn_api() {
    if let Some(root) = std::env::var_os(FIXTURE_ROOT) {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(check_turns(Path::new(&root)));
        return;
    }

    // Each executable override belongs to this test process only. The fake
    // CLIs never use the host's account or provider configuration.
    let directory = bruhs_os::temp::tempdir().unwrap();
    let root = directory.path();
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "builtin_headless_providers_stream_and_resume_through_the_turn_api",
            "--nocapture",
        ])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("BRUHS_WORKBENCH_DIR", root.join("workbench"))
        .env(FIXTURE_ROOT, root)
        .current_dir(root);

    for fixture in &FIXTURES {
        let executable = root.join(fixture.provider.as_str());
        let script = format!(
            r#"#!/bin/sh
if [ "$1" = debug ] && [ "$2" = config ]; then
    printf '%s\n' '{{}}'
    exit 0
fi
printf '%s\n' "$*" >> calls
/bin/cat >/dev/null
printf '%s\n' '{}'
"#,
            fixture.stream
        );
        fs::write(&executable, script).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).unwrap();
        child.env(fixture.executable_env, executable);
    }
    let output = child.output().unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

async fn check_turns(root: &Path) {
    let agents = AgentOrchestrator::new(Arc::new(BackgroundTaskRegistry::new()));
    for fixture in &FIXTURES {
        let provider = fixture.provider;
        let cwd = root.join(format!("{}-project", provider.as_str()));
        fs::create_dir(&cwd).expect("create the fixture project");
        let thread = ThreadId::new_v4();
        let model = format!("{}/default", provider.as_str());
        let mode = if provider == AgentProvider::Antigravity {
            PermissionMode::BypassPermissions
        } else {
            PermissionMode::Plan
        };
        for message in ["first turn", "second turn"] {
            let turn = AgentTurn::new(
                thread.clone(),
                message,
                cwd.to_str().expect("fixture project path is UTF-8"),
                &model,
                provider,
                mode,
            )
            .thread_access(ThreadAccess::Off);
            let mut stream = agents
                .send_message(turn, None)
                .expect("start the fixture turn");
            tokio::time::timeout(Duration::from_secs(15), async {
                let mut text = String::new();
                let mut completions = Vec::new();
                while let Some(event) = stream.next().await {
                    match event {
                        OrchestratorEvent::Query(QueryEvent::Text(delta)) => text.push_str(&delta),
                        OrchestratorEvent::Query(QueryEvent::Result {
                            result,
                            session_id,
                            is_error: false,
                            ..
                        }) => completions.push((result, session_id)),
                        OrchestratorEvent::Query(QueryEvent::Error(error)) => {
                            panic!("{provider:?}: {error}")
                        }
                        _ => {}
                    }
                }
                assert_eq!(text, ANSWER, "{provider:?}");
                assert_eq!(
                    completions,
                    [(ANSWER.into(), SESSION.into())],
                    "{provider:?}"
                );
            })
            .await
            .expect("the fixture turn must finish");
        }
        let calls = fs::read_to_string(cwd.join("calls")).expect("read the fixture's CLI calls");
        let calls: Vec<_> = calls.lines().collect();
        assert_eq!(calls.len(), 2, "{provider:?}");
        assert!(!calls[0].contains(fixture.resume_arg));
        assert!(
            calls[1]
                .split_whitespace()
                .any(|arg| arg == fixture.resume_arg),
            "{provider:?}: {calls:?}"
        );
    }
}
