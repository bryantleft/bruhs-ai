//! Explicit lookup only; normal restore/status work never calls this module.
use super::*;
use bruhs_models::mail::{
    sent_lookup_error, SentDraftRef, SentLookupTarget as Target, SENT_CONTEXT_CHANGED,
    SENT_NEWER_EDITS_LOCAL, SENT_WRONG_ACCOUNT,
};

fn draft_ref(value: &DeviceDraft) -> SentDraftRef<'_> {
    SentDraftRef {
        origin: &value.scope.origin,
        host_id: &value.scope.host_id,
        mailbox_id: &value.scope.mailbox_id,
        client_id: &value.client_id,
        provider: value.provider,
        latest_send: value.latest_send.as_ref(),
        pending_send: value.pending_send.as_ref(),
    }
}

fn start_target(job: &Job) -> Option<Target> {
    if job.running
        || job.review.is_some()
        || job.selecting_files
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

pub(super) fn available(job: &Job) -> bool {
    start_target(job).is_some()
}

fn lookup_error(error: crate::server_client::ServerError) -> String {
    let status = match error {
        crate::server_client::ServerError::Status { code, .. } => Some(code.as_u16()),
        _ => None,
    };
    sent_lookup_error(status).into()
}

async fn current_request(
    client: &ServerClient,
    target: &Target,
) -> Result<MailSentReconcileRequest, String> {
    let snapshot = client.mailboxes().await.map_err(lookup_error)?;
    if !target.snapshot_matches(&snapshot) {
        return Err(SENT_WRONG_ACCOUNT.into());
    }
    let connection = client
        .mail_connection(target.provider, Some(&target.mailbox))
        .await
        .map_err(lookup_error)?;
    target.request(&snapshot, connection)
}

impl MailComposer {
    fn sent_current(&self, k: &str, target: &Target, generation: u64) -> bool {
        !self.quitting
            && self.active.as_deref() == Some(k)
            && self.generation == generation
            && self.client.mail_compose_origin() == target.origin
            && self
                .jobs
                .get(k)
                .is_some_and(|job| target_current(target, job))
    }

    fn sent_failure(
        &mut self,
        k: &str,
        target: &Target,
        generation: u64,
        message: String,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(job) = self.jobs.get_mut(k) {
            if target_current(target, job) {
                job.phase = Phase::SentError;
                job.error = Some(message);
                self.focus_sent_feedback = Some((k.to_owned(), generation));
            }
        }
        cx.notify();
    }

    /// A user action, never invoked by restore, retry-save, status GET or polling.
    pub(super) fn check_sent(&mut self, cx: &mut Context<'_, Self>) {
        if self.quitting || self.loading {
            return;
        }
        let (Some(k), Some(store)) = (self.active.clone(), self.store.clone()) else {
            return;
        };
        let generation = self.generation;
        let target = {
            let Some(job) = self.jobs.get_mut(&k) else {
                return;
            };
            let Some(target) = start_target(job) else {
                return;
            };
            if self.client.mail_compose_origin() != target.origin {
                job.phase = Phase::SentError;
                job.error = Some(SENT_WRONG_ACCOUNT.into());
                self.focus_sent_feedback = Some((k, generation));
                cx.notify();
                return;
            }
            job.phase = Phase::Reconcile;
            job.error = None;
            target
        };
        let client = self.client.clone();
        let preflight_target = target.clone();
        let preflight = operation(cx, async move {
            current_request(&client, &preflight_target).await
        });
        cx.spawn(async move |this, cx| {
            let request = preflight.await;
            let ready = this.update(cx, |this, cx| {
                if !this.sent_current(&k, &target, generation) {
                    this.sent_failure(&k, &target, generation, SENT_CONTEXT_CHANGED.into(), cx); return None;
                }
                match request {
                    Ok(request) => Some((this.client.clone(), request)),
                    Err(message) => { this.sent_failure(&k, &target, generation, message, cx); None }
                }
            });
            let Ok(Some((client, request))) = ready else { return; };
            let mailbox = target.mailbox.clone(); let operation_id = target.operation.clone();
            let work = cx.update(|cx| operation(cx, async move {
                client.mail_send_reconcile(&mailbox, &operation_id, &request).await.map_err(lookup_error)
            }));
            let result = work.await;
            let snapshot = this.update(cx, |this, cx| {
                if !this.sent_current(&k, &target, generation) {
                    this.sent_failure(&k, &target, generation, SENT_CONTEXT_CHANGED.into(), cx); return None;
                }
                let status = match result {
                    Ok(status) if target.response_matches(&status) => status,
                    Ok(_) => { this.sent_failure(&k, &target, generation, SENT_CONTEXT_CHANGED.into(), cx); return None; }
                    Err(message) => { this.sent_failure(&k, &target, generation, message, cx); return None; }
                };
                let job = this.jobs.get_mut(&k)?;
                if status.state == MailDispatchState::Uncertain {
                    // Keep the full original operation/problem and copy exact.
                    job.phase = Phase::SentUnconfirmed; job.error = None;
                    this.focus_sent_feedback = Some((k.clone(), generation)); cx.notify(); return None;
                }
                job.value.latest_send = Some(status);
                job.value.pending_send = None;
                job.sequence = job.sequence.wrapping_add(1);
                job.running = true;
                let snapshot = (job.value.clone(), job.revision, job.sequence,
                    job.added.iter().map(|(id, bytes)| DeviceFileBytes { id: id.clone(), bytes: bytes.clone() }).collect::<Vec<_>>());
                cx.notify(); Some(snapshot)
            });
            let Ok(Some((value, revision, sequence, added))) = snapshot else { return; };
            let saved_ids = added.iter().map(|file| file.id.clone()).collect::<Vec<_>>();
            // Only persist the receipt locally; no server autosave or refresh.
            let save = cx.update(|cx| operation(cx, async move { store.save(value, revision, added).await.map_err(|e| e.to_string()) }));
            let result = save.await;
            let _ = this.update(cx, |this, cx| {
                let Some(job) = this.jobs.get_mut(&k) else { return; };
                if job.phase != Phase::Reconcile || job.sequence != sequence { return; }
                job.running = false;
                match result {
                    Ok(record) => {
                        job.revision = Some(record.revision); job.saved = sequence;
                        for id in saved_ids { job.added.remove(&id); }
                        job.phase = Phase::Ready;
                        job.error = job.value.dirty.then(|| SENT_NEWER_EDITS_LOCAL.into());
                    }
                    Err(error) => {
                        job.phase = Phase::Error;
                        job.error = Some(format!("Sent was verified, but its status could not be saved on this device. Keep this editor open. {error}"));
                    }
                }
                this.focus_sent_feedback = Some((k, generation)); cx.notify();
            });
        }).detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
