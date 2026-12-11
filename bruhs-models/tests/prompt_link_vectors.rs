use bruhs_models::logic::app_link::{parse_prompt_link, PromptDestination};
use serde::Deserialize;
#[derive(Deserialize)]
struct Vector {
    input: String,
    #[serde(default)]
    repeat_x: usize,
    kind: String,
    thread_id: Option<String>,
    text: Option<String>,
}
#[test]
fn shared_prompt_links() {
    let vectors: Vec<Vector> =
        serde_json::from_str(include_str!("fixtures/prompt-links.json")).unwrap();
    for v in vectors {
        let input = v.input.clone() + &"x".repeat(v.repeat_x);
        let (kind, thread, text) = match parse_prompt_link(&input) {
            Err(_) => ("invalid", None, None),
            Ok(None) => ("ignored", None, None),
            Ok(Some(link)) => {
                let id = match link.destination {
                    PromptDestination::Thread(id) => Some(id),
                    _ => None,
                };
                ("prompt", id, link.prompt.map(|p| p.text))
            }
        };
        assert_eq!(
            (kind, thread, text),
            (v.kind.as_str(), v.thread_id, v.text),
            "{}",
            v.input
        );
    }
}
