use super::super::process::{apply_env, CliProcess, Ending};
use super::error::{Error, Result};
use super::rollout;
use super::types::{
    hidden_profile, CodexAccess, QueryEvent, QueryOptions, Session, UsageInfo, HIDDEN_PROFILE,
};
use futures_core::Stream;
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::task::{Context, Poll};
use tokio::io::AsyncWriteExt;
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc;

/// Spawn the Codex CLI and return a stream of events.
///
/// The prompt is written to the CLI's stdin (the operand is `-`): `codex
/// exec` treats a `-` operand as "read stdin", so no prompt could otherwise
/// be passed through literally.
///
/// Dropping the stream kills and reaps the CLI. If the CLI fails, the last
/// event is [`QueryEvent::ProcessFailed`].
///
/// # Errors
///
/// [`Error::InvalidSessionId`] for a resume id starting with `-`,
/// [`Error::InvalidDenyReadPath`] for a [`QueryOptions::deny_read`] folder
/// that isn't UTF-8, [`Error::CliNotFound`] when `codex` is not on `PATH`,
/// and [`Error::Spawn`] for other spawn failures.
///
/// # Panics
///
/// Panics when called outside a Tokio runtime.
pub fn query(options: QueryOptions) -> Result<QueryStream> {
    if let Session::Resume(thread_id) = &options.session {
        if thread_id.starts_with('-') {
            return Err(Error::InvalidSessionId(thread_id.clone()));
        }
    }
    let mut cmd = command(&options).ok_or(Error::InvalidDenyReadPath)?;
    cmd.stdin(Stdio::piped());
    // Where this turn's rollout lines will start: before the CLI runs, the
    // resumed thread's rollout ends at its current length.
    let mut turn = TurnRecord {
        codex_home: (options.session != Session::Ephemeral)
            .then(|| rollout::codex_home(&options.env, &options.env_remove, options.inherit_env))
            .flatten(),
        ..TurnRecord::default()
    };
    if let (Some(home), Session::Resume(thread_id)) = (&turn.codex_home, &options.session) {
        turn.rollout = rollout::find_rollout(home, thread_id).map(|path| {
            let start = std::fs::metadata(&path).map_or(0, |meta| meta.len());
            (path, start)
        });
        if turn.rollout.is_none() {
            // Without the earlier total, the reported total is all there is.
            turn.codex_home = None;
        }
    }
    let mut process = CliProcess::spawn("codex", &mut cmd).map_err(Error::spawn)?;
    let stdin = process.take_stdin();
    let prompt = options.prompt;

    let (tx, rx) = mpsc::channel(256);
    let process_id = process.pid();
    tokio::spawn(async move {
        let ending = pump(&mut process, &tx, stdin, prompt, &mut turn).await;
        let failure = process.finish(ending).await;
        // Usage waits for the exit so the rollout is complete.
        if let Some(reported) = turn.usage.take() {
            let usage = turn.rollout_usage().await.unwrap_or(reported);
            let _ = tx.send(QueryEvent::Usage(usage)).await;
        }
        if let Some(failure) = failure {
            // If the consumer is already gone nobody needs the failure.
            let _ = tx.send(QueryEvent::ProcessFailed(failure)).await;
        }
    });

    Ok(QueryStream { process_id, rx })
}

/// The `codex` invocation for `options`, minus stdio setup.
///
/// Value-taking options use the single-argument `--flag=value` form so a
/// value that starts with `-` cannot be read as another flag. The operands
/// come last, after `--`: `[SESSION_ID] -`, where `-` makes codex read the
/// prompt from stdin. `None` when a [`QueryOptions::deny_read`] folder
/// can't be named.
fn command(options: &QueryOptions) -> Option<Command> {
    let mut cmd = crate::process::background_tokio_command("codex");

    for entry in &options.config {
        cmd.arg(format!("--config={}={}", entry.key(), entry.value()));
    }
    // A named profile, since `--sandbox` would override it (BNLE-83).
    let hidden = match options.access {
        CodexAccess::Sandboxed { sandbox, .. } if !options.deny_read.is_empty() => {
            let profile = hidden_profile(sandbox, &options.deny_read)?;
            cmd.arg(format!("--config=default_permissions=\"{HIDDEN_PROFILE}\""));
            cmd.arg(format!("--config=permissions.{HIDDEN_PROFILE}={profile}"));
            true
        }
        _ => false,
    };

    match options.access {
        CodexAccess::Sandboxed { approval, .. } => {
            cmd.arg(format!("--ask-for-approval={}", approval.as_str()));
        }
        CodexAccess::DangerouslyUnsandboxed => {
            cmd.arg("--dangerously-bypass-approvals-and-sandbox");
        }
    }

    if options.enable_web_search {
        cmd.arg("--search");
    }

    cmd.arg("exec").arg("--json");

    if let Some(ref model) = options.model {
        cmd.arg(format!("--model={model}"));
    }
    if options.standard_cyber_access {
        cmd.arg("--cyber-access-program=standard");
    }

    if let Some(ref profile) = options.profile {
        cmd.arg(format!("--profile={profile}"));
    }

    if let CodexAccess::Sandboxed { sandbox, .. } = options.access {
        if !hidden {
            cmd.arg(format!("--sandbox={}", sandbox.as_str()));
        }
    }

    let mut cd = OsString::from("--cd=");
    cd.push(&options.cwd);
    cmd.arg(cd);
    // Also run in that folder, so the process's working directory shows
    // which folder it uses (hosts check it before deleting a folder).
    if options.cwd.is_absolute() {
        cmd.current_dir(&options.cwd);
    }

    if options.session == Session::Ephemeral {
        cmd.arg("--ephemeral");
    }

    if options.skip_git_repo_check {
        cmd.arg("--skip-git-repo-check");
    }

    if options.ignore_user_config {
        cmd.arg("--ignore-user-config");
    }

    if options.ignore_rules {
        cmd.arg("--ignore-rules");
    }

    if matches!(options.session, Session::Resume(_)) {
        cmd.arg("resume");
    }
    for path in &options.images {
        let mut image = OsString::from("--image=");
        image.push(path);
        cmd.arg(image);
    }
    cmd.arg("--");
    if let Session::Resume(thread_id) = &options.session {
        cmd.arg(thread_id);
    }
    cmd.arg("-");

    apply_env(
        &mut cmd,
        options.inherit_env,
        &options.env_remove,
        &options.env,
    );
    Some(cmd)
}

/// What one turn learned along the way that its usage depends on.
#[derive(Default)]
struct TurnRecord {
    codex_home: Option<PathBuf>,
    /// The thread's rollout and its length before this turn, if resumed.
    rollout: Option<(PathBuf, u64)>,
    /// A new thread's id, from `thread.started`.
    thread_id: Option<String>,
    /// `turn.completed` usage (the thread's running total), held back.
    usage: Option<UsageInfo>,
}

impl TurnRecord {
    /// This turn's own usage from the rollout, or `None` when it cannot be
    /// read.
    async fn rollout_usage(&self) -> Option<UsageInfo> {
        let (path, start) = match (&self.rollout, &self.codex_home, &self.thread_id) {
            (Some((path, start)), _, _) => (path.clone(), *start),
            (None, Some(home), Some(thread_id)) => {
                let (home, thread_id) = (home.clone(), thread_id.clone());
                let path =
                    tokio::task::spawn_blocking(move || rollout::find_rollout(&home, &thread_id))
                        .await
                        .ok()??;
                (path, 0)
            }
            _ => return None,
        };
        tokio::task::spawn_blocking(move || {
            let contents = std::fs::read_to_string(path).ok()?;
            let start = usize::try_from(start).unwrap_or(usize::MAX);
            rollout::turn_usage(&contents, start)
        })
        .await
        .ok()?
    }
}

/// Send the prompt, then forward parsed stdout lines until the CLI or the
/// consumer is done. Usage is kept in `turn`, not forwarded.
async fn pump(
    process: &mut CliProcess,
    tx: &mpsc::Sender<QueryEvent>,
    stdin: Option<ChildStdin>,
    prompt: String,
    turn: &mut TurnRecord,
) -> Ending {
    let written = tokio::select! {
        () = tx.closed() => return Ending::ConsumerGone,
        written = write_prompt(stdin, &prompt) => written,
    };
    if let Err(e) = written {
        return Ending::Failed(format!("sending the prompt to codex failed: {e}"));
    }
    let mut pending_changes = std::collections::HashSet::new();
    loop {
        let line = match process.next_line(tx).await {
            Ok(line) => line,
            Err(ending) => return ending,
        };
        if line.trim().is_empty() {
            continue;
        }
        let event = match parse_cli_line(&line) {
            QueryEvent::Usage(usage) => {
                turn.usage = Some(usage);
                continue;
            }
            event => event,
        };
        if let QueryEvent::Init { thread_id } = &event {
            turn.thread_id = Some(thread_id.clone());
        }
        if let QueryEvent::Raw(json) = &event {
            if let Some(events) = file_change_events(json, &mut pending_changes) {
                for event in events {
                    if tx.send(event).await.is_err() {
                        return Ending::ConsumerGone;
                    }
                }
                continue;
            }
        }
        if tx.send(event).await.is_err() {
            return Ending::ConsumerGone;
        }
    }
}

/// Some CLI versions report a patch only once it finishes. In that case
/// emit the call immediately before its result so the timeline can pair them.
fn file_change_events(
    json: &serde_json::Value,
    pending: &mut std::collections::HashSet<String>,
) -> Option<Vec<QueryEvent>> {
    let item = &json["item"];
    if item["type"] != "file_change" {
        return None;
    }
    let id = item["id"].as_str()?;
    let finished = match json["type"].as_str()? {
        "item.started" => false,
        "item.completed" => true,
        _ => return None,
    };
    let needs_call = if finished {
        !pending.remove(id)
    } else {
        pending.insert(id.to_owned())
    };
    let mut events = Vec::new();
    if needs_call {
        events.push(QueryEvent::ToolCall {
            id: id.to_string(),
            tool: "File changes".to_owned(),
            input: serde_json::json!({ "changes": item["changes"] }),
        });
    }
    if finished {
        let lines = item["changes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|change| {
                Some(format!(
                    "{} {}",
                    change["kind"].as_str().unwrap_or("change"),
                    change["path"].as_str()?
                ))
            })
            .collect::<Vec<_>>();
        events.push(QueryEvent::ToolResult {
            tool_use_id: id.to_owned(),
            content: lines.join("\n"),
            is_error: item["status"] == "failed",
        });
    }
    Some(events)
}

/// Write the whole prompt and close stdin so codex sees EOF.
async fn write_prompt(stdin: Option<ChildStdin>, prompt: &str) -> io::Result<()> {
    let mut stdin = stdin.ok_or_else(|| io::Error::other("stdin was not piped"))?;
    stdin.write_all(prompt.as_bytes()).await?;
    stdin.shutdown().await
}

fn parse_cli_line(line: &str) -> QueryEvent {
    let json: serde_json::Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(e) => return QueryEvent::Error(format!("JSON parse error: {e}")),
    };

    let event_type = json
        .get("type")
        .and_then(|value| value.as_str())
        .unwrap_or("");

    match event_type {
        "thread.started" => QueryEvent::Init {
            thread_id: json
                .get("thread_id")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string(),
        },
        "item.started" => parse_item_started(json),
        "item.completed" => parse_item_completed(json),
        "turn.completed" => {
            let usage = json
                .get("usage")
                .and_then(|value| serde_json::from_value::<UsageInfo>(value.clone()).ok())
                .unwrap_or_default();
            QueryEvent::Usage(usage)
        }
        "turn.failed" => QueryEvent::Error(turn_failure_message(&json)),
        "error" => QueryEvent::StreamError(
            json.get("message")
                .and_then(|value| value.as_str())
                .unwrap_or("Codex reported an error")
                .to_string(),
        ),
        _ => QueryEvent::Raw(json),
    }
}

/// The plain-text reason of a `turn.failed` event: `error.message`, with
/// fallbacks for a bare `error` string or a top-level `message`.
fn turn_failure_message(json: &serde_json::Value) -> String {
    let error = json.get("error");
    error
        .and_then(|error| error.get("message"))
        .or(error)
        .or_else(|| json.get("message"))
        .and_then(|value| value.as_str())
        .unwrap_or("Codex turn failed")
        .to_string()
}

fn parse_item_started(json: serde_json::Value) -> QueryEvent {
    let Some(item) = json.get("item") else {
        return QueryEvent::Raw(json);
    };

    match item.get("type").and_then(|value| value.as_str()) {
        Some("mcp_tool_call") => QueryEvent::ToolCall {
            id: item["id"].as_str().unwrap_or_default().to_string(),
            tool: format!(
                "mcp__{}__{}",
                item["server"].as_str().unwrap_or_default(),
                item["tool"].as_str().unwrap_or_default()
            ),
            input: item["arguments"].clone(),
        },
        Some("command_execution") => {
            let id = item
                .get("id")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let command = item
                .get("command")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            QueryEvent::ToolCall {
                id,
                tool: "Bash".to_string(),
                input: serde_json::json!({ "command": command }),
            }
        }
        _ => QueryEvent::Raw(json),
    }
}

fn parse_item_completed(json: serde_json::Value) -> QueryEvent {
    let Some(item) = json.get("item") else {
        return QueryEvent::Raw(json);
    };

    match item.get("type").and_then(|value| value.as_str()) {
        Some("mcp_tool_call") => {
            let result = &item["result"];
            let content = result["content"].as_array().map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            QueryEvent::ToolResult {
                tool_use_id: item["id"].as_str().unwrap_or_default().to_string(),
                content: content.filter(|text| !text.is_empty()).unwrap_or_else(|| {
                    item["error"]["message"]
                        .as_str()
                        .map_or_else(|| result.to_string(), String::from)
                }),
                is_error: item["status"] == "failed"
                    || !item["error"].is_null()
                    || result["isError"] == true,
            }
        }
        Some("agent_message") => {
            let text = item
                .get("text")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            QueryEvent::Text(text)
        }
        Some("command_execution") => {
            let tool_use_id = item
                .get("id")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let content = item
                .get("aggregated_output")
                .and_then(|value| value.as_str())
                .unwrap_or("")
                .to_string();
            let exit_code = item.get("exit_code").and_then(|value| value.as_i64());
            let status = item.get("status").and_then(|value| value.as_str());
            let is_error = exit_code.unwrap_or(0) != 0 || status == Some("failed");
            QueryEvent::ToolResult {
                tool_use_id,
                content,
                is_error,
            }
        }
        _ => QueryEvent::Raw(json),
    }
}

/// The events of one [`query()`]. Dropping it kills and reaps the CLI.
#[derive(Debug)]
pub struct QueryStream {
    /// Host PID of the CLI spawned for this query.
    pub process_id: Option<u32>,
    rx: mpsc::Receiver<QueryEvent>,
}

impl Stream for QueryStream {
    type Item = QueryEvent;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::parse_cli_line;
    use super::QueryEvent;

    fn args_of(options: &super::QueryOptions) -> Vec<String> {
        super::command(options)
            .unwrap()
            .as_std()
            .get_args()
            .map(|a| a.to_str().unwrap().to_owned())
            .collect()
    }

    /// BNLE-83: a bruh's private folders reach Codex as a named permission
    /// profile, never with `--sandbox`, which would override it.
    #[test]
    fn hidden_folders_run_on_a_named_profile_instead_of_the_sandbox_flag() {
        use super::super::types::{ApprovalPolicy, CodexAccess, SandboxMode};
        let folders: Vec<std::path::PathBuf> = vec![
            "/data/core/imports".into(),
            "/Users/a/Library/Application Support/x \"y\"".into(),
            "/data/bruhs/*/browser/".into(),
        ];
        for (sandbox, parent) in [
            (SandboxMode::ReadOnly, ":read-only"),
            (SandboxMode::WorkspaceWrite, ":workspace"),
        ] {
            let mut options = super::QueryOptions::new("hi");
            options.access = CodexAccess::Sandboxed {
                sandbox,
                approval: ApprovalPolicy::Never,
            };
            options.deny_read = folders.clone();
            let args = args_of(&options);
            assert!(!args.iter().any(|a| a.starts_with("--sandbox")), "{args:?}");
            assert!(
                args.iter()
                    .any(|a| a == "--config=default_permissions=\"bruhs_hidden\""),
                "{args:?}"
            );
            let expected = format!(
                "--config=permissions.bruhs_hidden={{extends=\"{parent}\", filesystem={{\
                 \"/data/core/imports\"=\"none\", \
                 \"/Users/a/Library/Application Support/x \\\"y\\\"\"=\"none\", \
                 \"/data/bruhs/*/browser\"=\"none\", \
                 \"/data/bruhs/*/browser/**\"=\"none\"}}, \
                 network={{enabled=false}}}}"
            );
            assert!(args.contains(&expected), "{expected}\n{args:?}");
            // The profile comes before `exec`, as every global override does.
            let exec = args.iter().position(|a| a == "exec").unwrap();
            let profile = args.iter().position(|a| *a == expected).unwrap();
            assert!(profile < exec);

            options.deny_read.clear();
            let args = args_of(&options);
            assert!(args.contains(&format!("--sandbox={}", sandbox.as_str())));
            assert!(!args.iter().any(|a| a.contains("bruhs_hidden")), "{args:?}");
        }
        // No sandbox to narrow: nothing is added.
        let mut options = super::QueryOptions::new("hi");
        options.access = CodexAccess::DangerouslyUnsandboxed;
        options.deny_read = folders;
        assert!(!args_of(&options).iter().any(|a| a.contains("bruhs_hidden")));
    }

    /// A folder TOML can't name stops the turn rather than run it unhidden.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_not_utf8_stops_the_turn() {
        use std::os::unix::ffi::OsStrExt;
        let mut options = super::QueryOptions::new("hi");
        options.deny_read = vec![std::path::PathBuf::from(std::ffi::OsStr::from_bytes(
            b"/data/\xff",
        ))];
        assert!(super::command(&options).is_none());
        assert!(matches!(
            super::query(options),
            Err(super::Error::InvalidDenyReadPath)
        ));
    }

    /// The profile the turn gets keeps the installed CLI's own sandbox out
    /// of a hidden folder while the rest still reads (and, for
    /// workspace-write, writes in the workspace only). Run by hand:
    /// `cargo test -p bruhs-core codex_keeps_out -- --ignored`.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "runs the installed codex CLI (0.175 or later)"]
    fn codex_keeps_out_of_hidden_folders_in_its_sandbox() {
        use super::super::types::SandboxMode;
        let root = bruhs_os::temp::tempdir().unwrap();
        let root = std::fs::canonicalize(root.path()).unwrap();
        let (hidden, work) = (root.join("imports"), root.join("work"));
        std::fs::create_dir_all(hidden.join("batch")).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(hidden.join("batch/batch.json"), "canary").unwrap();
        std::fs::write(work.join("open.txt"), "open").unwrap();
        // Every bruh's browser profile, by pattern.
        let profiles = root.join("bruhs/*/browser");
        std::fs::create_dir_all(root.join("bruhs/b1/browser")).unwrap();
        std::fs::write(root.join("bruhs/b1/browser/Cookies"), "cookie").unwrap();
        std::fs::write(root.join("bruhs/b1/notes.md"), "notes").unwrap();
        for sandbox in [SandboxMode::ReadOnly, SandboxMode::WorkspaceWrite] {
            let profile =
                super::hidden_profile(sandbox, &[hidden.clone(), profiles.clone()]).unwrap();
            let run = |script: &str| {
                std::process::Command::new("codex")
                    .args(["sandbox", "--permission-profile", super::HIDDEN_PROFILE])
                    .arg("--cd")
                    .arg(&work)
                    .arg(format!(
                        "--config=permissions.{}={profile}",
                        super::HIDDEN_PROFILE
                    ))
                    .args(["--", "/bin/sh", "-c", script])
                    .output()
                    .unwrap()
            };
            let read = run(&format!(
                "cat {}",
                hidden.join("batch/batch.json").display()
            ));
            assert!(!read.status.success(), "{sandbox:?} read the hidden file");
            assert!(!String::from_utf8_lossy(&read.stdout).contains("canary"));
            let list = run(&format!("ls {}", hidden.display()));
            assert!(
                !list.status.success(),
                "{sandbox:?} listed the hidden folder"
            );
            let open = run("cat open.txt");
            assert_eq!(String::from_utf8_lossy(&open.stdout), "open", "{sandbox:?}");
            let cookie = run(&format!(
                "cat {}",
                root.join("bruhs/b1/browser/Cookies").display()
            ));
            assert!(
                !cookie.status.success(),
                "{sandbox:?} read a browser profile"
            );
            let notes = run(&format!("cat {}", root.join("bruhs/b1/notes.md").display()));
            assert_eq!(
                String::from_utf8_lossy(&notes.stdout),
                "notes",
                "{sandbox:?}"
            );
            let write = run("echo x > written.txt");
            assert_eq!(
                write.status.success(),
                sandbox == SandboxMode::WorkspaceWrite,
                "{sandbox:?}"
            );
            let _ = std::fs::remove_file(work.join("written.txt"));
            let into_hidden = run(&format!("echo x > {}", hidden.join("x").display()));
            assert!(
                !into_hidden.status.success(),
                "{sandbox:?} wrote the hidden folder"
            );
        }
    }

    #[test]
    fn fresh_and_resumed_turns_attach_each_image_to_the_selected_command() {
        use super::{QueryOptions, Session};
        for session in [Session::Ephemeral, Session::Resume("id".into())] {
            let mut options = QueryOptions::new("name this");
            options.session = session.clone();
            options.images = vec!["/tmp/a b.png".into(), "/tmp/c.png".into()];
            let cmd = super::command(&options).unwrap();
            let args: Vec<_> = cmd
                .as_std()
                .get_args()
                .map(|a| a.to_str().unwrap())
                .collect();
            let end = if matches!(session, Session::Resume(_)) {
                vec![
                    "resume",
                    "--image=/tmp/a b.png",
                    "--image=/tmp/c.png",
                    "--",
                    "id",
                    "-",
                ]
            } else {
                vec!["--image=/tmp/a b.png", "--image=/tmp/c.png", "--", "-"]
            };
            assert!(args.ends_with(&end));
        }
    }

    #[test]
    fn parse_cli_line_should_emit_init_when_thread_starts() {
        let line = r#"{"type":"thread.started","thread_id":"thread_123"}"#;

        let event = parse_cli_line(line);

        assert!(matches!(event, QueryEvent::Init { thread_id } if thread_id == "thread_123"));
    }

    #[test]
    fn parse_cli_line_should_emit_text_when_agent_message_completes() {
        let line = r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"pong"}}"#;

        let event = parse_cli_line(line);

        assert!(matches!(event, QueryEvent::Text(text) if text == "pong"));
    }

    #[test]
    fn parse_cli_line_should_emit_tool_call_when_command_starts() {
        let line = r#"{"type":"item.started","item":{"id":"item_0","type":"command_execution","command":"/bin/zsh -lc pwd","aggregated_output":"","exit_code":null,"status":"in_progress"}}"#;

        let event = parse_cli_line(line);

        assert!(
            matches!(event, QueryEvent::ToolCall { id, tool, input } if id == "item_0" && tool == "Bash" && input["command"] == "/bin/zsh -lc pwd")
        );
    }

    #[test]
    fn parse_cli_line_should_emit_tool_result_when_command_completes() {
        let line = r#"{"type":"item.completed","item":{"id":"item_0","type":"command_execution","command":"/bin/zsh -lc pwd","aggregated_output":"/repo\n","exit_code":0,"status":"completed"}}"#;

        let event = parse_cli_line(line);

        assert!(
            matches!(event, QueryEvent::ToolResult { tool_use_id, content, is_error } if tool_use_id == "item_0" && content == "/repo\n" && !is_error)
        );
    }

    #[test]
    fn file_changes_pair_even_without_a_start_event() {
        for has_start in [true, false] {
            let mut pending = std::collections::HashSet::new();
            let mut json = serde_json::json!({"type":"item.started","item":{"id":"patch","type":"file_change","changes":[{"kind":"update","path":"a.rs"}]}});
            let mut events = vec![];
            if has_start {
                events.extend(super::file_change_events(&json, &mut pending).unwrap());
            }
            json["type"] = "item.completed".into();
            events.extend(super::file_change_events(&json, &mut pending).unwrap());
            assert!(
                matches!(events.as_slice(), [QueryEvent::ToolCall { id, .. }, QueryEvent::ToolResult { tool_use_id, content, .. }] if id == tool_use_id && content == "update a.rs")
            );
        }
    }

    #[test]
    fn mcp_calls_keep_the_server_tool_and_literal_arguments() {
        let line = r#"{"type":"item.started","item":{"id":"item_1","type":"mcp_tool_call","server":"bruhs_secrets","tool":"request_secret","arguments":{"name":"Diagnostic","env_var":"SMOKE_CREDENTIAL","command":["/usr/bin/true"]},"result":null,"error":null,"status":"in_progress"}}"#;
        assert!(
            matches!(parse_cli_line(line), QueryEvent::ToolCall { id, tool, input }
            if id == "item_1" && tool == "mcp__bruhs_secrets__request_secret"
            && input["command"] == serde_json::json!(["/usr/bin/true"]))
        );
    }

    #[test]
    fn mcp_text_results_and_operation_errors_reach_the_transcript() {
        for (status, code, is_error) in [("completed", 0, false), ("completed", 41, true)] {
            let content = serde_json::json!({"status":status,"exit_code":code}).to_string();
            let line = serde_json::json!({
                "type":"item.completed", "item": {
                    "id":"item_1", "type":"mcp_tool_call", "status":"completed", "error":null,
                    "result":{"content":[{"type":"text","text":content}],"isError":is_error}
                }
            })
            .to_string();
            assert!(
                matches!(parse_cli_line(&line), QueryEvent::ToolResult { tool_use_id, content: actual, is_error: failed }
                if tool_use_id == "item_1" && actual == content && failed == is_error)
            );
        }
    }

    #[test]
    fn mcp_approval_denials_are_tool_failures() {
        let line = r#"{"type":"item.completed","item":{"id":"item_1","type":"mcp_tool_call","server":"bruhs_secrets","tool":"request_secret","result":null,"error":{"message":"MCP tool call requires approval, but approval policy is never"},"status":"failed"}}"#;
        assert!(
            matches!(parse_cli_line(line), QueryEvent::ToolResult { tool_use_id, content, is_error }
            if tool_use_id == "item_1" && content == "MCP tool call requires approval, but approval policy is never" && is_error)
        );
    }

    #[test]
    fn turn_failed_reason_is_plain_text() {
        let nested =
            r#"{"type":"turn.failed","error":{"message":"stream disconnected before completion"}}"#;
        assert!(
            matches!(parse_cli_line(nested), QueryEvent::Error(m) if m == "stream disconnected before completion")
        );
        let bare = r#"{"type":"turn.failed","error":"quota exceeded"}"#;
        assert!(matches!(parse_cli_line(bare), QueryEvent::Error(m) if m == "quota exceeded"));
        let unknown = r#"{"type":"turn.failed"}"#;
        assert!(
            matches!(parse_cli_line(unknown), QueryEvent::Error(m) if m == "Codex turn failed")
        );
    }

    #[test]
    fn top_level_error_events_are_stream_errors() {
        let line = r#"{"type":"error","message":"Reconnecting... waiting for network"}"#;
        assert!(
            matches!(parse_cli_line(line), QueryEvent::StreamError(m) if m == "Reconnecting... waiting for network")
        );
    }

    #[test]
    fn parse_cli_line_should_emit_usage_when_turn_completes() {
        let line = r#"{"type":"turn.completed","usage":{"input_tokens":10,"cached_input_tokens":4,"output_tokens":3,"reasoning_output_tokens":1}}"#;

        let event = parse_cli_line(line);

        assert!(
            matches!(event, QueryEvent::Usage(usage) if usage.input_tokens == 10 && usage.cached_input_tokens == 4 && usage.output_tokens == 3 && usage.reasoning_output_tokens == 1)
        );
    }
}
