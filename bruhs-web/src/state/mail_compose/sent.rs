//! Explicit Sent lookup, separate from automatic saved-status recovery.
use super::*;
use bruhs_models::mail::{
    sent_lookup_error, SentDraftRef, SentLookupTarget as Target, SENT_CONTEXT_CHANGED,
    SENT_NEWER_EDITS_LOCAL, SENT_WRONG_ACCOUNT,
};

fn draft_ref(value: &LocalDraft) -> SentDraftRef<'_> {
    SentDraftRef {
        origin: &value.origin,
        host_id: &value.host_id,
        mailbox_id: &value.mailbox_id,
        client_id: &value.client_id,
        provider: value.provider,
        latest_send: value.latest_send.as_ref(),
        pending_send: value.pending_send.as_ref(),
    }
}

fn start_target(job: &Job) -> Option<Target> {
    if job.running
        || job.review.is_some()
        || !matches!(
            job.phase,
            Phase::Ready | Phase::Error | Phase::SentUnconfirmed | Phase::SentError
        )
    {
        return None;
    }
    Target::capture(draft_ref(&job.value), job.sequence)
}

fn target_current(target: &Target, job: &Job) -> bool {
    job.phase == Phase::Reconcile
        && !job.running
        && Target::capture(draft_ref(&job.value), job.sequence).as_ref() == Some(target)
}

fn lookup_error(error: crate::api::ApiError) -> String {
    let status = match error {
        crate::api::ApiError::Http { status, .. } => Some(status),
        _ => None,
    };
    sent_lookup_error(status).into()
}

async fn current_request(target: &Target) -> Result<MailSentReconcileRequest, String> {
    let snapshot = crate::api::mail_snapshot().await.map_err(lookup_error)?;
    // Do not even fetch another account's connection after a host change.
    if !target.snapshot_matches(&snapshot) {
        return Err(SENT_WRONG_ACCOUNT.into());
    }
    let connection = crate::api::mail_connection(target.provider)
        .await
        .map_err(lookup_error)?;
    target.request(&snapshot, connection)
}

impl MailComposeState {
    pub fn can_check_sent(self) -> bool {
        !self.loading.get()
            && self.active.get().is_some_and(|value| {
                self.data()
                    .borrow()
                    .get(&key(&value))
                    .is_some_and(|job| start_target(job).is_some())
            })
    }

    pub fn sent_check_failed(self) -> bool {
        self.active.get().is_some_and(|value| {
            self.data()
                .borrow()
                .get(&key(&value))
                .is_some_and(|job| job.phase == Phase::SentError)
        })
    }

    fn focus_sent_feedback(self, k: String, generation: u64) {
        queue_microtask(move || {
            if self.generation.try_get_untracked() != Some(generation) || !self.selected(&k) {
                return;
            }
            if let Ok(Some(element)) = document().query_selector("[data-mail-compose-status]") {
                if let Ok(element) = element.dyn_into::<web_sys::HtmlElement>() {
                    let _ = element.focus();
                }
            }
        });
    }

    fn sent_current(
        self,
        k: &str,
        data: &Rc<RefCell<HashMap<String, Job>>>,
        target: &Target,
        generation: u64,
    ) -> bool {
        self.selected(k)
            && self.generation.try_get_untracked() == Some(generation)
            && data
                .borrow()
                .get(k)
                .is_some_and(|job| target_current(target, job))
    }

    fn sent_failure(
        self,
        k: &str,
        data: &Rc<RefCell<HashMap<String, Job>>>,
        target: &Target,
        generation: u64,
        message: String,
    ) {
        if let Some(job) = data.borrow_mut().get_mut(k) {
            if target_current(target, job) {
                job.phase = Phase::SentError;
                job.error = Some(message);
            }
        }
        self.publish(k, data);
        self.focus_sent_feedback(k.to_owned(), generation);
    }

    /// Only the explicit Check Sent control calls this; restoration stays GET-only.
    pub fn check_sent(self) {
        if !self.live() || self.loading.get_untracked() {
            return;
        }
        let Some(value) = self.active.get_untracked() else {
            return;
        };
        let k = key(&value);
        let data = self.data();
        let target = {
            let mut jobs = data.borrow_mut();
            let Some(job) = jobs.get_mut(&k) else {
                return;
            };
            let Some(target) = start_target(job) else {
                return;
            };
            if target.origin != crate::api::BASE_URL {
                job.phase = Phase::SentError;
                job.error = Some(SENT_WRONG_ACCOUNT.into());
                drop(jobs);
                self.publish(&k, &data);
                self.focus_sent_feedback(k.clone(), self.generation.get_untracked());
                return;
            }
            job.phase = Phase::Reconcile;
            job.error = None;
            target
        };
        let generation = self.generation.get_untracked();
        self.publish(&k, &data);
        wasm_bindgen_futures::spawn_local(async move {
            let request = current_request(&target).await;
            if !self.sent_current(&k, &data, &target, generation) {
                self.sent_failure(&k, &data, &target, generation, SENT_CONTEXT_CHANGED.into());
                return;
            }
            let request = match request {
                Ok(request) => request,
                Err(message) => {
                    self.sent_failure(&k, &data, &target, generation, message);
                    return;
                }
            };
            let result =
                api::mail_send_reconcile(&target.mailbox, &target.operation, &request).await;
            if !self.sent_current(&k, &data, &target, generation) {
                self.sent_failure(&k, &data, &target, generation, SENT_CONTEXT_CHANGED.into());
                return;
            }
            let status = match result {
                Ok(status) if target.response_matches(&status) => status,
                Ok(_) => {
                    self.sent_failure(&k, &data, &target, generation, SENT_CONTEXT_CHANGED.into());
                    return;
                }
                Err(error) => {
                    self.sent_failure(&k, &data, &target, generation, lookup_error(error));
                    return;
                }
            };
            if status.state == MailDispatchState::Uncertain {
                if let Some(job) = data.borrow_mut().get_mut(&k) {
                    if target_current(&target, job) {
                        job.phase = Phase::SentUnconfirmed;
                        job.error = None;
                    }
                }
                self.publish(&k, &data);
                self.focus_sent_feedback(k, generation);
                return; // No mutation of the original operation/problem or local copy.
            }
            let (value, revision, sequence, blobs) = {
                let mut jobs = data.borrow_mut();
                let Some(job) = jobs.get_mut(&k) else {
                    return;
                };
                if !target_current(&target, job) {
                    return;
                }
                job.value.latest_send = Some(status);
                job.value.pending_send = None;
                job.sequence = job.sequence.wrapping_add(1);
                job.running = true;
                (
                    job.value.clone(),
                    job.local_revision,
                    job.sequence,
                    job.blobs
                        .iter()
                        .map(|(id, blob)| (id.clone(), blob.clone()))
                        .collect::<Vec<_>>(),
                )
            };
            self.publish(&k, &data);
            // Persist only the status on this device. Never call the server
            // writer: newer text/files/revision and dirty state stay unchanged.
            let result = local::save(&value, revision, &blobs).await;
            if let Some(job) = data.borrow_mut().get_mut(&k) {
                if job.phase != Phase::Reconcile || job.sequence != sequence {
                    return;
                }
                job.running = false;
                match result {
                    Ok(record) => {
                        job.local_revision = Some(record.revision);
                        job.saved_sequence = sequence;
                        for (id, _) in blobs {
                            job.blobs.remove(&id);
                        }
                        job.phase = Phase::Ready;
                        job.error = job.value.dirty.then(|| SENT_NEWER_EDITS_LOCAL.into());
                    }
                    Err(error) => {
                        job.phase = Phase::Error;
                        job.error = Some(format!("Sent was verified, but its status could not be saved on this device. Keep this editor open. {error}"));
                    }
                }
            }
            self.publish(&k, &data);
            self.focus_sent_feedback(k, generation);
        });
    }
}

#[cfg(test)]
mod tests;
