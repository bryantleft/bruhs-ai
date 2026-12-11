//! Local simulator fixture using the desktop host's real TLS, pairing and command broker.
#[path = "mobile_companion_host/tasks.rs"]
mod tasks;
use bruhs_core::mobile::{
    authority::{MobileAuthority, MobileLaunch},
    MobileError, MobileHost, MobileHostConfig, MobilePending, MobileResult, MobileTransport,
};
use bruhs_models::{mobile::*, Uuid};
use sha2::{Digest as _, Sha256};
use std::{collections::HashSet, path::PathBuf, time::Duration};

const THREAD: &str = "96c949f3-499b-41df-980b-f17b7004505a";

struct Desktop {
    snapshot: MobileThreadSnapshot,
    links: HashSet<Uuid>,
    attachments: HashSet<Uuid>,
}

impl Desktop {
    fn new(include_multiselect: bool) -> Result<Self, serde_json::Error> {
        let mut snapshot: MobileThreadSnapshot = serde_json::from_value(serde_json::json!({
            "thread":{"id":THREAD, "title":"Review the companion", "project":"Fixture", "updated_at_ms":0, "state":"needs_approval", "needs_answer":true},
            "messages":[], "next_before":null, "queued_prompts":0, "laptop_action_required":false,
            "permission":{"request_id":"permission","turn_generation":1,"tool":"Review file","input":"notes.txt",
                "review_hash":format!("{:x}", Sha256::digest(b"Review file: notes.txt")),"can_allow":true},
            "question":{"request_id":"question","turn_generation":1,"review_hash":format!("{:x}", Sha256::digest(b"Which build did you verify? Simulator / Device")),"responding":false,"can_attach":true,
                "questions":[{"header":"Release check","question":"Which build did you verify?","options":[{"label":"Simulator"},{"label":"Device"}]}]}
        }))?;
        if let Some(question) = snapshot.question.as_mut().filter(|_| include_multiselect) {
            question.questions.push(serde_json::from_value(serde_json::json!({
                "header":"Appearance", "question":"Which appearances did you check?", "multiSelect":true,
                "options":[{"label":"Light mode"},{"label":"Dark mode"}]
            }))?);
            question.review_hash = format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&question.questions)?)
            );
        }
        Ok(Self {
            snapshot,
            links: HashSet::new(),
            attachments: HashSet::new(),
        })
    }

    fn read(&self, read: MobileRead) -> MobileResult<MobileReadReply> {
        match read {
            MobileRead::Threads { offset } => Ok(MobileReadReply::Threads(MobileThreadPage {
                threads: if offset == 0 {
                    vec![self.snapshot.thread.clone()]
                } else {
                    vec![]
                },
                next_offset: None,
            })),
            MobileRead::Thread { thread_id, .. } if thread_id == THREAD => {
                Ok(MobileReadReply::Thread(Box::new(self.snapshot.clone())))
            }
            MobileRead::Diff {
                thread_id,
                offset: 0,
                ..
            } if thread_id == THREAD => Ok(MobileReadReply::Text(MobileTextPage {
                text: "+ Verified the Rust companion\n".into(),
                offset: 0,
                next_offset: None,
                revision: "1".into(),
                source_truncated: false,
            })),
            MobileRead::LinkedDraft { link_id } if self.links.contains(&link_id) => {
                Ok(MobileReadReply::LinkedDraft(MobileLinkedDraft {
                    link_id,
                    state: MobileLinkStatus::Ready {
                        thread_id: THREAD.into(),
                        model: "fixture".into(),
                        model_fallback: false,
                        without_project: true,
                    },
                }))
            }
            _ => Err(MobileError::Invalid("Unknown fixture resource".into())),
        }
    }

    fn dispatch(&mut self, id: Uuid, action: &MobileAction) -> MobileResult<MobileCommandOutcome> {
        match action {
            MobileAction::Prompt { thread_id, text } if thread_id == THREAD => {
                let index = self.snapshot.messages.len();
                self.snapshot.messages.push(MobileMessage {
                    index,
                    role: "user".into(),
                    text: text.clone(),
                    byte_offset: 0,
                    full_bytes: text.len(),
                    streaming: false,
                    reference: format!("message-{index}"),
                });
            }
            MobileAction::Permission {
                thread_id,
                request_id,
                review_hash,
                turn_generation,
                ..
            } if thread_id == THREAD
                && self.snapshot.permission.as_ref().is_some_and(|r| {
                    &r.request_id == request_id
                        && &r.review_hash == review_hash
                        && r.turn_generation == *turn_generation
                }) =>
            {
                self.snapshot.permission = None;
                self.snapshot.thread.state = MobileThreadState::Idle;
            }
            MobileAction::AnswerQuestion {
                thread_id,
                request_id,
                review_hash,
                turn_generation,
                reply,
            } if thread_id == THREAD
                && self.snapshot.question.as_ref().is_some_and(|r| {
                    &r.request_id == request_id
                        && &r.review_hash == review_hash
                        && r.turn_generation == *turn_generation
                }) =>
            {
                if let MobileQuestionReply::Answer { answers } = reply {
                    if self
                        .snapshot
                        .question
                        .as_ref()
                        .is_none_or(|q| answers.len() != q.questions.len())
                        || answers
                            .iter()
                            .flat_map(|a| &a.attachments)
                            .any(|a| !self.attachments.contains(a))
                    {
                        return Err(MobileError::Invalid("Unknown answer or attachment".into()));
                    }
                }
                self.snapshot.question = None;
                self.snapshot.thread.needs_answer = false;
            }
            MobileAction::OpenLinkedDraft { .. } => {
                self.links.insert(id);
            }
            _ => {
                return Err(MobileError::Conflict(
                    "This fixture request has changed.".into(),
                ))
            }
        }
        Ok(MobileCommandOutcome::Accepted { queued: false })
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let tmp = bruhs_os::temp::tempdir()?;
    let authority =
        MobileAuthority::open(tmp.path().join("devices.json"), MobileLaunch::isolated()).await?;
    let certs = std::env::var_os("BRUHS_MOBILE_FIXTURE_TLS").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mobile"),
        PathBuf::from,
    );
    let (host, mut requests) = MobileHost::start(
        MobileHostConfig {
            bind: "127.0.0.1:0".parse()?,
            origin: "https://localhost:0".parse()?,
            transport: MobileTransport::DirectTls {
                certificate: certs.join("localhost.pem"),
                private_key: certs.join("localhost-test-key.pem"),
            },
        },
        authority.clone(),
    )
    .await?;
    let offer = authority.begin_pairing(
        host.origin(),
        [
            MobileScope::Read,
            MobileScope::Diff,
            MobileScope::Prompt,
            MobileScope::Approve,
            MobileScope::LinkedDrafts,
        ]
        .into(),
        Duration::from_secs(3600),
    )?;
    println!("{}", offer.url.as_str());
    tasks::start(std::env::args().any(|arg| arg == "--interrupt-first-task")).await?;
    let mut desktop = Desktop::new(std::env::args().any(|arg| arg == "--multi-select"))?;
    while let Some(request) = requests.recv().await {
        match request {
            MobilePending::Read {
                lease,
                read,
                respond,
            } => {
                let _ = respond.send(
                    lease
                        .with_scope(read.scope(), || desktop.read(read))
                        .and_then(|r| r),
                );
            }
            MobilePending::Command {
                lease,
                ticket,
                respond,
            } => {
                let _ = respond.send(authority.commit(&lease, &ticket, |action| {
                    desktop.dispatch(ticket.id(), action)
                }));
            }
            MobilePending::QuestionFile {
                lease,
                file,
                respond,
            } => {
                let result = lease
                    .with_scope(MobileScope::Prompt, || {
                        if file.upload.thread_id.as_str() != THREAD
                            || file.upload.question != 0
                            || !desktop.snapshot.question.as_ref().is_some_and(|q| {
                                file.upload.request_id == q.request_id
                                    && file.review_hash == q.review_hash
                                    && file.turn_generation == q.turn_generation
                            })
                        {
                            return Err(MobileError::Conflict("Question changed".into()));
                        }
                        if file.bytes.is_some() {
                            desktop.attachments.insert(file.upload.upload_id);
                        } else {
                            desktop.attachments.remove(&file.upload.upload_id);
                        }
                        Ok(())
                    })
                    .and_then(|r| r);
                let _ = respond.send(result);
            }
        }
    }
    Ok(())
}
