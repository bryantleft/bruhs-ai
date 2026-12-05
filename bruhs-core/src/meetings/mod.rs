//! Server-side meeting persistence: [`SqliteMeetingStore`] on disk and
//! [`InMemoryMeetingStore`] for tests. The store API is split by area
//! ([`MeetingRecords`], [`PeopleStore`], [`SummaryGenerationStore`],
//! [`SpeakerLinkJobs`]); [`MeetingStore`] is all four together.

#[cfg(test)]
mod contact_sync_tests;
pub mod error;
mod generation;
pub use generation::{GenerationOutcome, GenerationReservation};
mod capture_failures;
mod link_jobs;
#[cfg(test)]
mod local_focus_tests;
pub use link_jobs::SpeakerLinkJob;
pub mod in_memory;
#[cfg(test)]
mod merge_resolution_tests;
#[cfg(test)]
mod merge_retry_tests;
#[cfg(test)]
mod opt_out_tests;
#[cfg(test)]
mod people_lifecycle_tests;
mod person_changes;
mod speaker_linking;
#[cfg(test)]
mod summary_tests;
mod summary_update;
pub use summary_update::SummaryUpdate;
pub mod sqlite;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transcript_tests;

pub use error::{MeetingStoreError, MeetingStoreResult};

pub(crate) fn valid_chunk_id(segment_id: &str) -> MeetingStoreResult<()> {
    if segment_id.trim().is_empty()
        || segment_id.len() > 1024
        || segment_id.chars().any(char::is_control)
    {
        Err(MeetingStoreError::InvalidInput(
            "Transcript chunk identity must be valid.".into(),
        ))
    } else {
        Ok(())
    }
}
pub use in_memory::InMemoryMeetingStore;
pub use sqlite::SqliteMeetingStore;

use bruhs_models::{Meeting, MeetingStatus, PersonProfile, TranscriptSegment};
use futures_util::future::BoxFuture;
use std::collections::HashMap;
use std::sync::Arc;

/// Result of [`PeopleStore::insert_person_if_absent`].
#[derive(Debug, Clone, PartialEq)]
pub enum PersonInsert {
    /// The contact was new and is now saved.
    Created(PersonProfile),
    /// A contact with that id already existed; this is it, unchanged.
    Existing(PersonProfile),
}

impl PersonInsert {
    /// The saved contact, either way.
    pub fn into_person(self) -> PersonProfile {
        match self {
            Self::Created(person) | Self::Existing(person) => person,
        }
    }
}

/// Fields of a meeting to change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeetingPatch {
    pub title: Option<String>,
    pub status: Option<MeetingStatus>,
    pub ended_at_ms: Option<f64>,
}

impl MeetingPatch {
    /// Apply to `meeting`. A failed meeting stays failed (a late "ended"
    /// does not revive it) and keeps the end time it failed with.
    pub(crate) fn apply(self, meeting: &mut Meeting) {
        if let Some(title) = self.title {
            meeting.title = title;
        }
        if let Some(status) = self.status {
            if !(meeting.status == MeetingStatus::Failed && status == MeetingStatus::Ended) {
                meeting.status = status;
            }
        }
        if let Some(ended) = self.ended_at_ms {
            if meeting.status != MeetingStatus::Failed || meeting.ended_at_ms.is_none() {
                meeting.ended_at_ms = Some(ended);
            }
        }
    }
}

// ── Traits ───────────────────────────────────────────────────────────────────

/// Meetings, their transcripts and per-meeting metadata.
pub trait MeetingRecords: Send + Sync {
    /// Atomically fail only the matching recording attempt, preserving all
    /// transcript/summary data. Replays and stale attempts do not change versions.
    fn apply_capture_failure<'a>(
        &'a self,
        receipt: &'a bruhs_models::CaptureFailureReceipt,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>>;

    /// Local metadata only. Kept separate from transcripts, summaries and exports.
    fn append_local_focus(
        &self,
        observation: bruhs_models::LocalFocusObservation,
    ) -> BoxFuture<'_, MeetingStoreResult<()>>;

    fn list_local_focus<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<bruhs_models::LocalFocusObservation>>>;

    fn create_meeting(&self, meeting: Meeting) -> BoxFuture<'_, MeetingStoreResult<Meeting>>;

    fn get_meeting<'a>(&'a self, id: &'a str)
        -> BoxFuture<'a, MeetingStoreResult<Option<Meeting>>>;

    fn list_meetings(&self) -> BoxFuture<'_, MeetingStoreResult<Vec<Meeting>>>;

    /// Insert a meeting or replay an identical insert. Existing meetings require
    /// field-specific mutations, so delayed snapshots cannot erase newer fields.
    fn upsert_meeting(&self, meeting: Meeting) -> BoxFuture<'_, MeetingStoreResult<Meeting>>;

    /// Apply `patch`; `None` when there is no such meeting.
    fn patch_meeting<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
        patch: MeetingPatch,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<Meeting>>>;

    fn patch_meeting_summary<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
        summary: bruhs_models::MeetingSummary,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<bruhs_models::Meeting>>>;

    fn patch_speaker_label<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speaker_id: &'a bruhs_models::ids::SpeakerId,
        label: String,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;

    fn patch_meeting_thread_id<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        thread_id: &'a bruhs_models::ids::ThreadId,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;

    /// For each Speaker in `speakers`, insert into Meeting.speakers if
    /// no entry with the same id exists. Existing entries are preserved
    /// verbatim (user renames are not clobbered).
    fn ensure_meeting_speakers<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speakers: Vec<bruhs_models::Speaker>,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;

    /// Toggle `Meeting.skip_observations`. Returns the updated meeting or an
    /// error if no meeting with `meeting_id` exists.
    fn patch_meeting_skip_observations<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        skip: bool,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;

    /// Delete a meeting and, in the same commit, every person observation
    /// derived from it (PEOPLE-14). `false` when there was no such meeting,
    /// and then nothing changes.
    fn delete_meeting<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>> {
        Box::pin(async move { Ok(self.delete_meeting_and_observations(id).await?.is_some()) })
    }

    /// [`Self::delete_meeting`], reporting how many derived observations left
    /// with the meeting in the same commit. `None` when there was no such
    /// meeting, and then nothing changes.
    fn delete_meeting_and_observations<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<usize>>>;

    fn append_segment(&self, segment: TranscriptSegment) -> BoxFuture<'_, MeetingStoreResult<()>>;

    /// Drop one transcript chunk and ignore later capture replays of its id.
    /// The meeting must exist. An unknown chunk is still remembered so an
    /// in-flight partial cannot reappear. Repeating the call changes nothing.
    fn remove_segment<'a>(
        &'a self,
        meeting_id: &'a str,
        segment_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<()>>;

    /// Whether capture replays of this chunk must be ignored.
    fn segment_removed<'a>(
        &'a self,
        meeting_id: &'a str,
        segment_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>>;

    /// Removed chunk ids for this meeting, in sorted order.
    fn removed_segment_ids<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<String>>>;

    fn list_segments<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<TranscriptSegment>>>;

    /// Cache a validated capture snapshot against the exact pre-fetch baseline.
    /// A stale reply, missing segment or rewritten final speech cannot replace saved data.
    fn cache_transcript<'a>(
        &'a self,
        meeting_id: &'a str,
        expected: Vec<TranscriptSegment>,
        incoming: Vec<TranscriptSegment>,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<TranscriptSegment>>>;
}

/// People (contacts), their observations, voices and merges, and linking meeting speakers to them.
pub trait PeopleStore: Send + Sync {
    /// Insert a new identity or replay an identical insert. Existing profiles
    /// require field-specific mutations; a client timestamp cannot authorize replacement.
    fn upsert_person(
        &self,
        person: PersonProfile,
    ) -> BoxFuture<'_, MeetingStoreResult<PersonProfile>>;

    /// Insert `person` unless a contact with its id exists, in one atomic
    /// step: [`PersonInsert::Existing`] returns the saved contact unchanged
    /// (whatever `person` says), so concurrent creates of one id yield
    /// exactly one [`PersonInsert::Created`]. An id that was merged away is
    /// a conflict.
    fn insert_person_if_absent(
        &self,
        person: PersonProfile,
    ) -> BoxFuture<'_, MeetingStoreResult<PersonInsert>>;

    fn list_people(&self) -> BoxFuture<'_, MeetingStoreResult<Vec<PersonProfile>>>;

    fn get_person<'a>(
        &'a self,
        id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<PersonProfile>>>;

    /// Identity/version-only keyset page. Pages never imply deletion.
    fn person_versions<'a>(
        &'a self,
        after: Option<&'a str>,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonVersionPage>>;

    /// At most 64 unique identities in one read snapshot; missing identities are omitted.
    fn get_people<'a>(
        &'a self,
        ids: &'a [String],
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<PersonProfile>>>;

    /// Read-only resolution for at most 64 unique cached identities missing from
    /// the server directory. Unknown identities are not evidence of deletion.
    fn resolve_person_merges<'a>(
        &'a self,
        ids: &'a [String],
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<bruhs_models::PersonMergeResolution>>>;

    fn append_person_observations(
        &self,
        by_display_name: HashMap<String, Vec<bruhs_models::PersonObservation>>,
    ) -> BoxFuture<'_, MeetingStoreResult<Vec<PersonProfile>>>;

    /// Find the best-matching PersonProfile for an L2-normalized embedding.
    /// Returns the highest-similarity profile if it exceeds `threshold`
    /// (cosine similarity in 0..1). Profiles without voice_embedding are
    /// ignored.
    fn match_centroid_to_person<'a>(
        &'a self,
        embedding: &'a [f32],
        threshold: f32,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<PersonProfile>>>;

    /// Set or overwrite PersonProfile.voice_embedding. Errors if no
    /// profile exists with this id.
    fn upsert_voice_embedding<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        embedding: Vec<f32>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Background identification must not overwrite an explicitly enrolled voice.
    fn fill_voice_embedding<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        embedding: Vec<f32>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Toggle `PersonProfile.tracked`. Returns the updated profile or an error
    /// if no profile with `person_id` exists.
    fn patch_person_tracked<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        tracked: bool,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Delete all `PersonObservation` entries across all `PersonProfile`s where
    /// `at_meeting_id == meeting_id`. Updates `updated_at` for each modified
    /// profile. Returns the total count of deleted observations.
    fn delete_observations_for_meeting<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
    ) -> BoxFuture<'a, MeetingStoreResult<usize>>;

    /// Rename a PersonProfile's `display_name`. Trims whitespace and rejects
    /// empty names. Returns the updated profile or an error if not found.
    fn rename_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        new_name: String,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Absorb `source_id` into `target_id`:
    /// - Moves all source observations to target.
    /// - Copies source voice_embedding to target only if target has none.
    /// - Appends source display_name to target aliases (case-insensitive dedupe).
    /// - Updates target updated_at.
    /// - Deletes source from the people map.
    ///
    /// Returns the updated target or an error if either id is missing or
    /// source_id == target_id.
    fn merge_person_into<'a>(
        &'a self,
        source_id: &'a bruhs_models::ids::PersonId,
        target_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Delete a contact (PEOPLE-10). Its observations and aliases go with it.
    /// Meeting speakers and summary action items linked to it stay, unlinked.
    /// Merge redirects that ended at it are removed so retired ids resolve as
    /// unknown. The store keeps an archive so [`Self::restore_person`] needs
    /// only the id. Errors with `PersonNotFound` for an unknown id.
    fn delete_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonDeletion>>;

    /// Undo [`Self::delete_person`]: put the contact back with a new version,
    /// relink the speakers and action items it lost that are still unlinked,
    /// and reinstate its merge redirects. `PersonNotFound` when nothing was
    /// archived; `Conflict` when the id is live or merged again.
    fn restore_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Undo a merge (PEOPLE-09). The source returns from its original; the
    /// target loses only what the merge brought, so later edits survive.
    /// Meeting links the merge moved go back when the merge recorded them.
    /// `PersonNotFound` when `source_id` was never merged; `Conflict` when
    /// the source is live, the target is no longer live, or another contact
    /// was merged into the source.
    fn unmerge_person<'a>(
        &'a self,
        source_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonUnmerge>>;

    /// Replace a contact's aliases (PEOPLE-04). The list is normalized with
    /// [`bruhs_models::normalize_aliases`]. A newly added alias that another
    /// contact answers to is refused as `Conflict` and nothing changes.
    fn set_person_aliases<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        aliases: Vec<String>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>>;

    /// Phase 3d: manually link a speaker entry in a meeting to an existing
    /// PersonProfile. Updates the Speaker entry's `label` to the person's
    /// `display_name` and sets `person_id`. If no Speaker entry with
    /// `speaker_id` exists in the meeting, one is created.
    ///
    /// v1 does NOT transfer voice_embedding (deferred to Phase 3e).
    ///
    /// Returns the updated Meeting. Errors if meeting or person not found.
    fn link_speaker_to_person<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speaker_id: &'a bruhs_models::ids::SpeakerId,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;
}

/// Summary generation: reservations, receipts and the atomic commit of a generated summary.
pub trait SummaryGenerationStore: Send + Sync {
    /// Discover unresolved legacy requests whose client did not retain an identity.
    fn pending_summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<bruhs_models::SummaryGenerationReceipt>>>;

    /// Reserve once, serializing generation per meeting across clients.
    fn begin_summary_generation(
        &self,
        request: bruhs_models::SummaryGenerationRequest,
    ) -> BoxFuture<'_, MeetingStoreResult<GenerationReservation>>;

    fn summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
        request_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<bruhs_models::SummaryGenerationReceipt>>>;

    /// Stop accepting this result: a still-pending receipt settles as
    /// `outcome`; a terminal one is unchanged. Cancellation never replays or
    /// starts a provider.
    fn finish_summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
        request_id: &'a str,
        outcome: GenerationOutcome,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::SummaryGenerationReceipt>>;

    /// Refuse a request's result before it reaches the server. An unknown identity
    /// becomes a cancelled tombstone; a pending one is cancelled; terminal ones are unchanged.
    fn fence_summary_generation(
        &self,
        request: bruhs_models::SummaryGenerationRequest,
    ) -> BoxFuture<'_, MeetingStoreResult<bruhs_models::SummaryGenerationReceipt>>;

    /// The receipt and all generated records share the same atomic commit.
    fn commit_summary_generation<'a>(
        &'a self,
        request_id: &'a str,
        update: SummaryUpdate,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>>;

    /// Relevant participant/observation versions before generation, without voice data.
    fn summary_people_versions<'a>(
        &'a self,
        expected: &'a Meeting,
    ) -> BoxFuture<'a, MeetingStoreResult<std::collections::BTreeMap<String, i64>>>;

    /// Atomically save a generated summary and its observation changes. A stale
    /// meeting/transcript, invalid result or contact failure saves neither.
    fn commit_summary(&self, update: SummaryUpdate) -> BoxFuture<'_, MeetingStoreResult<Meeting>>;
}

/// The durable queue of automatic speaker-linking work.
pub trait SpeakerLinkJobs: Send + Sync {
    /// Persist/coalesce work for an existing meeting before acknowledging its event.
    /// A fresh token fences acknowledgments from an older in-flight attempt.
    fn enqueue_speaker_link<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<()>>;

    /// Import an at-least-once capture receipt without resetting the same pending
    /// job's retry delay. Completed linking remains idempotent on later replay.
    fn enqueue_capture_receipt<'a>(
        &'a self,
        receipt: &'a bruhs_models::CaptureRecoveryReceipt,
    ) -> BoxFuture<'a, MeetingStoreResult<()>>;

    /// Read at most one due job. Taking a job does not remove it or hide it on restart.
    fn next_speaker_link(
        &self,
        now_ms: i64,
    ) -> BoxFuture<'_, MeetingStoreResult<Option<SpeakerLinkJob>>>;

    /// Only acknowledge the exact receipt that was processed, after the linking commit.
    fn finish_speaker_link<'a>(
        &'a self,
        job: &'a SpeakerLinkJob,
    ) -> BoxFuture<'a, MeetingStoreResult<()>>;

    /// Persist bounded exponential backoff, without discarding the job.
    fn retry_speaker_link<'a>(
        &'a self,
        job: &'a SpeakerLinkJob,
        now_ms: i64,
    ) -> BoxFuture<'a, MeetingStoreResult<()>>;

    /// Atomically select/create speaker identities and attach every missing
    /// cluster. Completed replays preserve existing choices and record versions.
    fn link_speaker_centroids<'a>(
        &'a self,
        meeting_id: &'a str,
        centroids: &'a bruhs_models::CentroidsFile,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>>;
}

/// Everything a meeting backend stores. Implemented automatically for any
/// type that implements the four area traits, so `dyn MeetingStore` keeps
/// working for callers that need all of it.
pub trait MeetingStore:
    MeetingRecords + PeopleStore + SummaryGenerationStore + SpeakerLinkJobs
{
}

impl<T> MeetingStore for T where
    T: MeetingRecords + PeopleStore + SummaryGenerationStore + SpeakerLinkJobs + ?Sized
{
}

// ── Utilities ────────────────────────────────────────────────────────────────

/// Walk all meetings. For each meeting whose `status == Live` and whose `id`
/// is not `active_meeting_id`, set the status to `Failed`.
///
/// Called on server boot (`AppState::reconcile_orphaned_meetings`) so stale Live meetings
/// (left over from a daemon crash or server restart) don't remain stuck in the
/// Live state. If the daemon reports a currently-active meeting via `active_meeting_id`,
/// that meeting is left untouched.
pub async fn mark_orphaned_live_as_failed(
    store: &dyn MeetingStore,
    active_meeting_id: Option<&str>,
) -> MeetingStoreResult<usize> {
    let meetings = store.list_meetings().await?;
    let mut count = 0usize;
    for m in meetings {
        if m.status != MeetingStatus::Live {
            continue;
        }
        if active_meeting_id.is_some_and(|a| a == m.id) {
            continue;
        }
        let id = match bruhs_models::ids::MeetingId::try_from(m.id.as_str()) {
            Ok(id) => id,
            Err(e) => {
                tracing::warn!("mark_orphaned_live_as_failed: skipping malformed id: {e}");
                continue;
            }
        };
        store
            .patch_meeting(
                &id,
                MeetingPatch {
                    status: Some(MeetingStatus::Failed),
                    ..MeetingPatch::default()
                },
            )
            .await?;
        count += 1;
        tracing::info!(
            "mark_orphaned_live_as_failed: meeting {} marked Failed (daemon crash recovery)",
            m.id
        );
    }
    Ok(count)
}

/// Convenience helper for `AppState::new`.
pub fn default_meeting_store() -> Arc<dyn MeetingStore> {
    Arc::new(InMemoryMeetingStore::new())
}
