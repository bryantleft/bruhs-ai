//! `/second-opinion`: one read-only review of a thread's last answer by the
//! other local provider. It is not a turn of the thread: no session is
//! saved, nothing can be edited, and the run is bounded, so it never changes
//! the thread's own provider session or its prompt cache.

use crate::agent::providers;
use crate::agent::UsageInfo;
use bruhs_models::agent::AgentProvider;
use bruhs_models::logic::handoff::{reviewer_for, second_opinion_prompt};
use std::time::Duration;

/// Longest a review may run.
const REVIEW_TIMEOUT: Duration = Duration::from_secs(300);

/// What to review.
#[derive(Debug, Clone)]
pub struct ReviewRequest {
    /// The provider of the thread under review; the other one reviews.
    pub thread_provider: AgentProvider,
    /// Where the reviewer reads code.
    pub project_path: String,
    /// What the user asked for.
    pub task: String,
    /// The answer under review.
    pub answer: String,
    /// What to look at most closely; may be empty.
    pub focus: String,
    /// The reviewer's model, from the user's task models. `None` uses the
    /// reviewer's default. The caller checks it is one the reviewer runs.
    pub reviewer_model: Option<String>,
}

/// A finished review.
#[derive(Debug, Clone)]
pub struct Review {
    pub reviewer: AgentProvider,
    pub text: String,
    pub usage: UsageInfo,
}

/// Why no review came back.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ReviewError {
    #[error("{0}")]
    Failed(String),
    #[error("The reviewer returned no text.")]
    Empty,
    #[error("The review took longer than five minutes.")]
    TimedOut,
}

/// Run the review and wait for its text.
///
/// # Errors
///
/// [`ReviewError`] when the reviewer CLI cannot start, fails, says nothing,
/// or runs past five minutes.
pub async fn second_opinion(request: ReviewRequest) -> Result<Review, ReviewError> {
    let reviewer = reviewer_for(request.thread_provider);
    crate::agent_extensions::availability::require_enabled_for_project(
        reviewer,
        request.project_path.as_ref(),
    )
    .map_err(ReviewError::Failed)?;
    let prompt = second_opinion_prompt(&request.focus, &request.task, &request.answer);
    let (text, usage) = tokio::time::timeout(
        REVIEW_TIMEOUT,
        providers::review(
            reviewer,
            prompt,
            &request.project_path,
            request.reviewer_model,
        ),
    )
    .await
    .map_err(|_| ReviewError::TimedOut)??;
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err(ReviewError::Empty);
    }
    Ok(Review {
        reviewer,
        text,
        usage,
    })
}
