use super::{query, QueryEvent, QueryOptions};
use futures_util::StreamExt;

#[tokio::test]
#[ignore = "uses the signed-in Codex CLI and spends tokens"]
async fn live_usage() {
    let dir = bruhs_os::temp::tempdir().unwrap();
    let mut thread = None;
    for prompt in ["Reply with only: ok", "Reply with only: ok2"] {
        let mut options = QueryOptions::new(prompt)
            .cwd(dir.path())
            .skip_git_repo_check(true);
        if let Some(id) = &thread {
            options = options.resume(id);
        }
        let mut stream = query(options).expect("spawn codex");
        while let Some(event) = stream.next().await {
            match event {
                QueryEvent::Init { thread_id } => thread = Some(thread_id),
                QueryEvent::Usage(usage) => println!("{prompt:?}: {usage:?}"),
                _ => {}
            }
        }
    }
    assert!(thread.is_some(), "Codex did not announce a session");
}
