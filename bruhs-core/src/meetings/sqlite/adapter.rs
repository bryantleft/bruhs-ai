use super::*;
use crate::meetings::{MeetingRecords, PeopleStore, SpeakerLinkJobs, SummaryGenerationStore};
use bruhs_models::{
    Meeting, MeetingSummary, PersonObservation, PersonProfile, Speaker, TranscriptSegment,
};
use futures_util::future::BoxFuture;
use std::collections::HashMap;

impl MeetingRecords for SqliteMeetingStore {
    fn apply_capture_failure<'a>(
        &'a self,
        receipt: &'a bruhs_models::CaptureFailureReceipt,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>> {
        Box::pin(async move {
            let receipt = receipt.clone();
            self.call(move |connection| {
                write(connection, |tx| {
                    let mut meeting = records::required(
                        records::meeting(tx, &receipt.meeting_id)?,
                        &receipt.meeting_id,
                    )?;
                    let changed = crate::meetings::capture_failures::apply(&mut meeting, &receipt)?;
                    if changed {
                        records::save_meeting(tx, &meeting)?;
                    }
                    Ok(changed)
                })
            })
            .await
        })
    }

    fn append_local_focus(
        &self,
        observation: bruhs_models::LocalFocusObservation,
    ) -> BoxFuture<'_, MeetingStoreResult<()>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| local_focus::append(tx, &observation))
            })
            .await
        })
    }

    fn list_local_focus<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<bruhs_models::LocalFocusObservation>>> {
        Box::pin(async move {
            let id = meeting_id.to_owned();
            self.call(move |connection| local_focus::list(connection, &id))
                .await
        })
    }

    fn create_meeting(&self, meeting: Meeting) -> BoxFuture<'_, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| {
                    if let Some(current) = records::meeting(tx, &meeting.id)? {
                        if current != meeting {
                            return Err(MeetingStoreError::Conflict(
                                "Meeting already exists.".into(),
                            ));
                        }
                        return Ok(current);
                    }
                    records::save_meeting(tx, &meeting)?;
                    Ok(meeting)
                })
            })
            .await
        })
    }

    fn get_meeting<'a>(
        &'a self,
        id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<Meeting>>> {
        Box::pin(async move {
            let id = id.to_owned();
            self.call(move |connection| records::meeting(connection, &id))
                .await
        })
    }

    fn list_meetings(&self) -> BoxFuture<'_, MeetingStoreResult<Vec<Meeting>>> {
        Box::pin(async move {
            self.call(|connection| {
                all(
                    connection,
                    "SELECT id,payload FROM meetings ORDER BY started DESC,id",
                    |id, value: &Meeting| value.id == id,
                )
            })
            .await
        })
    }

    fn upsert_meeting(&self, meeting: Meeting) -> BoxFuture<'_, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| {
                    if let Some(current) = records::meeting(tx, &meeting.id)? {
                        if current != meeting {
                            return Err(MeetingStoreError::Conflict(
                                "Meeting already exists; use a field-specific update.".into(),
                            ));
                        }
                        return Ok(current);
                    }
                    records::save_meeting(tx, &meeting)?;
                    Ok(meeting)
                })
            })
            .await
        })
    }

    fn patch_meeting<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
        patch: crate::meetings::MeetingPatch,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<Meeting>>> {
        Box::pin(async move {
            let id = id.as_str();
            let id = id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::edit_meeting(tx, &id, |meeting| {
                        patch.apply(meeting);
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn patch_meeting_summary<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
        summary: MeetingSummary,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<Meeting>>> {
        Box::pin(async move {
            let id = id.as_str();
            let id = id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::edit_meeting(tx, &id, |meeting| {
                        meeting.summary = Some(summary);
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn patch_speaker_label<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speaker_id: &'a bruhs_models::ids::SpeakerId,
        label: String,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let speaker_id = speaker_id.as_str();
            let (meeting_id, speaker_id) = (meeting_id.to_owned(), speaker_id.to_owned());
            self.call(move |connection| {
                write(connection, |tx| {
                    records::required(
                        records::edit_meeting(tx, &meeting_id, |meeting| {
                            let speaker = meeting
                                .speakers
                                .iter_mut()
                                .find(|speaker| speaker.id == speaker_id)
                                .ok_or_else(|| MeetingStoreError::SpeakerNotFound {
                                    meeting_id: meeting_id.clone(),
                                    speaker_id,
                                })?;
                            speaker.label = label;
                            Ok(())
                        })?,
                        &meeting_id,
                    )
                })
            })
            .await
        })
    }

    fn patch_meeting_thread_id<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        thread_id: &'a bruhs_models::ids::ThreadId,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let thread_id = thread_id.as_str();
            let (id, thread_id) = (meeting_id.to_owned(), thread_id.to_owned());
            self.call(move |connection| {
                write(connection, |tx| {
                    records::required(
                        records::edit_meeting(tx, &id, |meeting| {
                            meeting.thread_id = Some(thread_id);
                            Ok(())
                        })?,
                        &id,
                    )
                })
            })
            .await
        })
    }

    fn ensure_meeting_speakers<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speakers: Vec<Speaker>,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let id = meeting_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::required(
                        records::edit_meeting(tx, &id, |meeting| {
                            for speaker in speakers {
                                if !meeting.speakers.iter().any(|prior| prior.id == speaker.id) {
                                    meeting.speakers.push(speaker);
                                }
                            }
                            Ok(())
                        })?,
                        &id,
                    )
                })
            })
            .await
        })
    }

    fn patch_meeting_skip_observations<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        skip: bool,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let id = meeting_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::required(
                        records::edit_meeting(tx, &id, |meeting| {
                            meeting.skip_observations = skip;
                            Ok(())
                        })?,
                        &id,
                    )
                })
            })
            .await
        })
    }

    fn delete_meeting_and_observations<'a>(
        &'a self,
        id: &'a bruhs_models::ids::MeetingId,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<usize>>> {
        Box::pin(async move {
            let id = id.as_str();
            let id = id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    // PEOPLE-14: the observations derived from a meeting leave
                    // with it, in the same commit. An unknown id changes nothing.
                    if records::meeting(tx, &id)?.is_none() {
                        return Ok(None);
                    }
                    let dropped = contacts::drop_meeting_observations(tx, &id)?;
                    let deleted = tx.execute("DELETE FROM meetings WHERE id=?1", [&id])? != 0;
                    Ok(deleted.then_some(dropped))
                })
            })
            .await
        })
    }

    fn append_segment(&self, segment: TranscriptSegment) -> BoxFuture<'_, MeetingStoreResult<()>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| records::append_segment(tx, &segment))
            })
            .await
        })
    }

    fn remove_segment<'a>(
        &'a self,
        meeting_id: &'a str,
        segment_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<()>> {
        Box::pin(async move {
            let meeting_id = meeting_id.to_owned();
            let segment_id = segment_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::remove_segment(tx, &meeting_id, &segment_id)
                })
            })
            .await
        })
    }

    fn segment_removed<'a>(
        &'a self,
        meeting_id: &'a str,
        segment_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>> {
        Box::pin(async move {
            let meeting_id = meeting_id.to_owned();
            let segment_id = segment_id.to_owned();
            self.call(move |connection| {
                records::segment_removed(connection, &meeting_id, &segment_id)
            })
            .await
        })
    }

    fn removed_segment_ids<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<String>>> {
        Box::pin(async move {
            let meeting_id = meeting_id.to_owned();
            self.call(move |connection| records::removed_segment_ids(connection, &meeting_id))
                .await
        })
    }

    fn list_segments<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<TranscriptSegment>>> {
        Box::pin(async move {
            let id = meeting_id.to_owned();
            self.call(move |connection| records::segments(connection, &id))
                .await
        })
    }

    fn cache_transcript<'a>(
        &'a self,
        meeting_id: &'a str,
        expected: Vec<TranscriptSegment>,
        incoming: Vec<TranscriptSegment>,
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<TranscriptSegment>>> {
        Box::pin(async move {
            let id = meeting_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    records::cache_transcript(tx, &id, expected, incoming)
                })
            })
            .await
        })
    }
}

impl PeopleStore for SqliteMeetingStore {
    fn upsert_person(
        &self,
        person: PersonProfile,
    ) -> BoxFuture<'_, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            self.call(move |connection| write(connection, |tx| contacts::insert(tx, person)))
                .await
        })
    }

    fn insert_person_if_absent(
        &self,
        person: PersonProfile,
    ) -> BoxFuture<'_, MeetingStoreResult<crate::meetings::PersonInsert>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| contacts::insert_if_absent(tx, person))
            })
            .await
        })
    }

    fn list_people(&self) -> BoxFuture<'_, MeetingStoreResult<Vec<PersonProfile>>> {
        Box::pin(async move { self.call(|connection| contacts::list(connection)).await })
    }

    fn get_person<'a>(
        &'a self,
        id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<PersonProfile>>> {
        Box::pin(async move {
            let id = id.to_owned();
            self.call(move |connection| contacts::person(connection, &id))
                .await
        })
    }

    fn person_versions<'a>(
        &'a self,
        after: Option<&'a str>,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonVersionPage>> {
        Box::pin(async move {
            let after = after.unwrap_or_default().to_owned();
            self.call(move |connection| super::contact_sync::versions(connection, &after))
                .await
        })
    }

    fn get_people<'a>(
        &'a self,
        ids: &'a [String],
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<PersonProfile>>> {
        Box::pin(async move {
            crate::meetings::person_changes::validate_resolution_ids(ids)?;
            let ids = encode(&ids)?;
            self.call(move |connection| super::contact_sync::profiles(connection, &ids))
                .await
        })
    }

    fn resolve_person_merges<'a>(
        &'a self,
        ids: &'a [String],
    ) -> BoxFuture<'a, MeetingStoreResult<Vec<bruhs_models::PersonMergeResolution>>> {
        Box::pin(async move {
            crate::meetings::person_changes::validate_resolution_ids(ids)?;
            let ids = encode(&ids)?;
            self.call(move |connection| contacts::resolve_merges(connection, &ids))
                .await
        })
    }

    fn append_person_observations(
        &self,
        by_display_name: HashMap<String, Vec<PersonObservation>>,
    ) -> BoxFuture<'_, MeetingStoreResult<Vec<PersonProfile>>> {
        Box::pin(async move {
            self.call(move |connection| {
                write(connection, |tx| contacts::observations(tx, by_display_name))
            })
            .await
        })
    }

    fn match_centroid_to_person<'a>(
        &'a self,
        embedding: &'a [f32],
        threshold: f32,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<PersonProfile>>> {
        Box::pin(async move {
            let embedding = embedding.to_vec();
            self.call(move |connection| contacts::match_voice(connection, &embedding, threshold))
                .await
        })
    }

    fn upsert_voice_embedding<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        embedding: Vec<f32>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let person_id = person_id.as_str();
            let id = person_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    contacts::edit(tx, &id, |person| {
                        person.voice_embedding = Some(embedding);
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn fill_voice_embedding<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        embedding: Vec<f32>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let person_id = person_id.as_str();
            let id = person_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    let current = contacts::required(tx, &id)?;
                    if current.voice_embedding.is_some() {
                        return Ok(current);
                    }
                    contacts::edit(tx, &id, |person| {
                        person.voice_embedding = Some(embedding);
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn patch_person_tracked<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        tracked: bool,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let person_id = person_id.as_str();
            let id = person_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    contacts::edit(tx, &id, |person| {
                        person.tracked = tracked;
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn delete_observations_for_meeting<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
    ) -> BoxFuture<'a, MeetingStoreResult<usize>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let id = meeting_id.to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    contacts::drop_meeting_observations(tx, &id)
                })
            })
            .await
        })
    }

    fn rename_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        new_name: String,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let person_id = person_id.as_str();
            let id = person_id.to_owned();
            let name = new_name.trim().to_owned();
            self.call(move |connection| {
                write(connection, |tx| {
                    contacts::edit(tx, &id, |person| {
                        person.display_name = name;
                        Ok(())
                    })
                })
            })
            .await
        })
    }

    fn merge_person_into<'a>(
        &'a self,
        source_id: &'a bruhs_models::ids::PersonId,
        target_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let source_id = source_id.as_str();
            let target_id = target_id.as_str();
            let (source, target) = (source_id.to_owned(), target_id.to_owned());
            self.call(move |connection| {
                write(connection, |tx| contacts::merge(tx, &source, &target))
            })
            .await
        })
    }

    fn delete_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonDeletion>> {
        Box::pin(async move {
            let id = person_id.as_str().to_owned();
            self.call(move |connection| write(connection, |tx| contacts::delete(tx, &id)))
                .await
        })
    }

    fn restore_person<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let id = person_id.as_str().to_owned();
            self.call(move |connection| write(connection, |tx| contacts::restore(tx, &id)))
                .await
        })
    }

    fn unmerge_person<'a>(
        &'a self,
        source_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::PersonUnmerge>> {
        Box::pin(async move {
            let id = source_id.as_str().to_owned();
            self.call(move |connection| write(connection, |tx| contacts::unmerge(tx, &id)))
                .await
        })
    }

    fn set_person_aliases<'a>(
        &'a self,
        person_id: &'a bruhs_models::ids::PersonId,
        aliases: Vec<String>,
    ) -> BoxFuture<'a, MeetingStoreResult<PersonProfile>> {
        Box::pin(async move {
            let id = person_id.as_str().to_owned();
            self.call(move |connection| {
                write(connection, |tx| contacts::set_aliases(tx, &id, &aliases))
            })
            .await
        })
    }

    fn link_speaker_to_person<'a>(
        &'a self,
        meeting_id: &'a bruhs_models::ids::MeetingId,
        speaker_id: &'a bruhs_models::ids::SpeakerId,
        person_id: &'a bruhs_models::ids::PersonId,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let meeting_id = meeting_id.as_str();
            let speaker_id = speaker_id.as_str();
            let person_id = person_id.as_str();
            let (id, speaker_id, person_id) = (
                meeting_id.to_owned(),
                speaker_id.to_owned(),
                person_id.to_owned(),
            );
            self.call(move |connection| {
                write(connection, |tx| {
                    let person = contacts::required(tx, &person_id)?;
                    records::required(
                        records::edit_meeting(tx, &id, |meeting| {
                            if let Some(speaker) = meeting
                                .speakers
                                .iter_mut()
                                .find(|speaker| speaker.id == speaker_id)
                            {
                                speaker.label = person.display_name;
                                speaker.person_id = Some(person_id);
                            } else {
                                meeting.speakers.push(Speaker {
                                    id: speaker_id,
                                    label: person.display_name,
                                    person_id: Some(person_id),
                                    color: None,
                                });
                            }
                            Ok(())
                        })?,
                        &id,
                    )
                })
            })
            .await
        })
    }
}

impl SummaryGenerationStore for SqliteMeetingStore {
    fn pending_summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<bruhs_models::SummaryGenerationReceipt>>> {
        Box::pin(async move {
            let meeting = meeting_id.to_owned();
            self.call(move |connection| generation::pending(connection, &meeting))
                .await
        })
    }

    fn begin_summary_generation(
        &self,
        request: bruhs_models::SummaryGenerationRequest,
    ) -> BoxFuture<'_, MeetingStoreResult<crate::meetings::GenerationReservation>> {
        Box::pin(async move {
            self.call(move |connection| write(connection, |tx| generation::begin(tx, request)))
                .await
        })
    }

    fn summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
        request_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<Option<bruhs_models::SummaryGenerationReceipt>>> {
        Box::pin(async move {
            let (meeting, id) = (meeting_id.to_owned(), request_id.to_owned());
            self.call(move |connection| generation::get(connection, &meeting, &id))
                .await
        })
    }

    fn finish_summary_generation<'a>(
        &'a self,
        meeting_id: &'a str,
        request_id: &'a str,
        outcome: crate::meetings::GenerationOutcome,
    ) -> BoxFuture<'a, MeetingStoreResult<bruhs_models::SummaryGenerationReceipt>> {
        Box::pin(async move {
            let (meeting, id) = (meeting_id.to_owned(), request_id.to_owned());
            self.call(move |connection| {
                write(connection, |tx| {
                    generation::finish(tx, &meeting, &id, outcome)
                })
            })
            .await
        })
    }

    fn fence_summary_generation(
        &self,
        request: bruhs_models::SummaryGenerationRequest,
    ) -> BoxFuture<'_, MeetingStoreResult<bruhs_models::SummaryGenerationReceipt>> {
        Box::pin(async move {
            self.call(move |connection| write(connection, |tx| generation::fence(tx, request)))
                .await
        })
    }

    fn commit_summary_generation<'a>(
        &'a self,
        request_id: &'a str,
        update: crate::meetings::SummaryUpdate,
    ) -> BoxFuture<'a, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            let id = request_id.to_owned();
            self.call(move |connection| write(connection, |tx| generation::commit(tx, &id, update)))
                .await
        })
    }

    fn summary_people_versions<'a>(
        &'a self,
        expected: &'a Meeting,
    ) -> BoxFuture<'a, MeetingStoreResult<std::collections::BTreeMap<String, i64>>> {
        Box::pin(async move {
            let expected = expected.clone();
            self.call(move |connection| {
                write(connection, |tx| {
                    summaries::participant_versions(tx, &expected)
                })
            })
            .await
        })
    }

    fn commit_summary(
        &self,
        update: crate::meetings::SummaryUpdate,
    ) -> BoxFuture<'_, MeetingStoreResult<Meeting>> {
        Box::pin(async move {
            self.call(move |connection| write(connection, |tx| summaries::commit(tx, update)))
                .await
        })
    }
}

impl SpeakerLinkJobs for SqliteMeetingStore {
    fn enqueue_speaker_link<'a>(
        &'a self,
        meeting_id: &'a str,
    ) -> BoxFuture<'a, MeetingStoreResult<()>> {
        Box::pin(async move {
            let job = crate::meetings::SpeakerLinkJob::new(meeting_id);
            self.call(move |connection| write(connection, |tx| link_jobs::enqueue(tx, &job)))
                .await
        })
    }

    fn enqueue_capture_receipt<'a>(
        &'a self,
        receipt: &'a bruhs_models::CaptureRecoveryReceipt,
    ) -> BoxFuture<'a, MeetingStoreResult<()>> {
        Box::pin(async move {
            let job = crate::meetings::SpeakerLinkJob::from_capture(receipt)?;
            self.call(move |connection| write(connection, |tx| link_jobs::enqueue(tx, &job)))
                .await
        })
    }

    fn next_speaker_link(
        &self,
        now_ms: i64,
    ) -> BoxFuture<'_, MeetingStoreResult<Option<crate::meetings::SpeakerLinkJob>>> {
        Box::pin(async move {
            self.call(move |connection| link_jobs::next(connection, now_ms))
                .await
        })
    }

    fn finish_speaker_link<'a>(
        &'a self,
        job: &'a crate::meetings::SpeakerLinkJob,
    ) -> BoxFuture<'a, MeetingStoreResult<()>> {
        Box::pin(async move {
            let job = job.clone();
            self.call(move |connection| write(connection, |tx| link_jobs::finish(tx, &job)))
                .await
        })
    }

    fn retry_speaker_link<'a>(
        &'a self,
        job: &'a crate::meetings::SpeakerLinkJob,
        now_ms: i64,
    ) -> BoxFuture<'a, MeetingStoreResult<()>> {
        Box::pin(async move {
            let job = job.clone();
            self.call(move |connection| write(connection, |tx| link_jobs::retry(tx, &job, now_ms)))
                .await
        })
    }

    fn link_speaker_centroids<'a>(
        &'a self,
        meeting_id: &'a str,
        centroids: &'a bruhs_models::CentroidsFile,
    ) -> BoxFuture<'a, MeetingStoreResult<bool>> {
        Box::pin(async move {
            let id = meeting_id.to_owned();
            let centroids = centroids.clone();
            self.call(move |connection| {
                write(connection, |tx| {
                    let meeting = records::required(records::meeting(tx, &id)?, &id)?;
                    if !crate::meetings::speaker_linking::needs_linking(&meeting, &centroids) {
                        return Ok(false);
                    }
                    let people = contacts::list(tx)?
                        .into_iter()
                        .map(|person| (person.id.clone(), person))
                        .collect();
                    let Some(update) =
                        crate::meetings::speaker_linking::plan(meeting, &people, &centroids)?
                    else {
                        return Ok(false);
                    };
                    for person in update.people.values() {
                        contacts::save(tx, person)?;
                    }
                    records::save_meeting(tx, &update.meeting)?;
                    Ok(true)
                })
            })
            .await
        })
    }
}
