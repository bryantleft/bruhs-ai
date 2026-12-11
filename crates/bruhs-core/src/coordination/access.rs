use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AccessScope {
    Owner,
    Keybindings {
        editable: bool,
    },
    Projects,
    ProjectNames,
    ProjectUsage {
        #[serde(default)]
        rename: bool,
    },
    ProjectUsageHistory {
        #[serde(default)]
        rename: bool,
        #[serde(default)]
        limits: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        edit_prices: bool,
    },
    ProjectSchedules {
        #[serde(default)]
        rename: bool,
        #[serde(default)]
        toggle: bool,
        #[serde(default)]
        run: bool,
        #[serde(default)]
        delete: bool,
        #[serde(default)]
        deliveries: bool,
        #[serde(default)]
        edit: bool,
        #[serde(default)]
        conversations: bool,
        #[serde(default)]
        read_threads: bool,
        #[serde(default)]
        reply_threads: bool,
        #[serde(default)]
        usage: bool,
        #[serde(default)]
        usage_history: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        edit_usage_prices: bool,
    },
    Guest {
        task_id: ThreadId,
    },
}

impl AccessScope {
    pub fn shares_usage(&self) -> bool {
        matches!(
            self,
            Self::ProjectUsage { .. }
                | Self::ProjectUsageHistory { limits: true, .. }
                | Self::ProjectSchedules { usage: true, .. }
        )
    }

    pub fn shares_usage_history(&self) -> bool {
        matches!(
            self,
            Self::ProjectUsageHistory { .. }
                | Self::ProjectSchedules {
                    usage_history: true,
                    ..
                }
        )
    }

    pub fn edits_usage_prices(&self) -> bool {
        matches!(
            self,
            Self::ProjectUsageHistory {
                edit_prices: true,
                ..
            } | Self::ProjectSchedules {
                usage_history: true,
                edit_usage_prices: true,
                ..
            }
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccessGrant {
    pub id: String,
    pub scope: AccessScope,
    #[serde(default)]
    pub provider_updates: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start_project_threads: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approve_project_threads: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub share_project_threads: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent_grant: Option<String>,
    pub expires_at: EpochMs,
}

/// Returned only to the local owner that creates a grant. Never logged or
/// included in a task snapshot, and only a SHA-256 digest is saved on disk.
#[derive(Serialize)]
pub struct IssuedAccess {
    pub grant: AccessGrant,
    pub token: String,
}

#[derive(Default, Deserialize)]
pub struct ProjectCapabilities {
    #[serde(default)]
    pub provider_updates: bool,
    #[serde(default)]
    pub start_project_threads: bool,
    #[serde(default)]
    pub approve_project_threads: bool,
    #[serde(default)]
    pub share_project_threads: bool,
}

impl CoordinationRuntime {
    pub async fn issue_access(
        &self,
        scope: AccessScope,
        lifetime_seconds: u32,
    ) -> Result<IssuedAccess, CoordinationError> {
        self.issue_access_with_capabilities(scope, lifetime_seconds, ProjectCapabilities::default())
            .await
    }

    pub async fn issue_access_with_capabilities(
        &self,
        scope: AccessScope,
        lifetime_seconds: u32,
        capabilities: ProjectCapabilities,
    ) -> Result<IssuedAccess, CoordinationError> {
        if (capabilities.provider_updates || capabilities.start_project_threads)
            && !matches!(
                &scope,
                AccessScope::Projects
                    | AccessScope::ProjectNames
                    | AccessScope::ProjectUsage { .. }
                    | AccessScope::ProjectUsageHistory { .. }
                    | AccessScope::ProjectSchedules { .. }
            )
        {
            return Err(invalid("Project capabilities require a Projects grant."));
        }
        if (capabilities.approve_project_threads || capabilities.share_project_threads)
            && !capabilities.start_project_threads
        {
            return Err(invalid(
                "Conversation approvals and sharing require a grant that can start conversations.",
            ));
        }
        if lifetime_seconds == 0 {
            return Err(invalid("Choose an access lifetime greater than zero."));
        }
        let expires_at = EpochMs::now()
            .as_millis()
            .checked_add(i64::from(lifetime_seconds) * 1000)
            .and_then(|time| EpochMs::new(time).ok())
            .ok_or_else(|| invalid("Access expiry is outside the supported date range."))?;
        let mut data = self.0.data.lock().await;
        if let AccessScope::Guest { task_id } = &scope {
            if !data.tasks.contains_key(task_id) {
                return Err(not_found(task_id));
            }
        }
        let issued = record_grant(&mut data, scope, expires_at, capabilities, None);
        self.persist(&mut data).await?;
        drop(data);
        Ok(issued)
    }

    pub(super) async fn issue_linked_guest(
        &self,
        data: &mut Data,
        parent: AccessGrant,
        task_id: ThreadId,
    ) -> Result<IssuedAccess, CoordinationError> {
        let now = EpochMs::now();
        let expires_at = EpochMs::new(now.as_millis().saturating_add(3_600_000))
            .map_err(storage)?
            .min(parent.expires_at);
        data.grants.retain(|_, grant| {
            grant.parent_grant.as_deref() != Some(&parent.id) || grant.expires_at > now
        });
        let scope = AccessScope::Guest { task_id };
        let issued = record_grant(
            data,
            scope,
            expires_at,
            ProjectCapabilities::default(),
            Some(parent.id),
        );
        self.persist(data).await?;
        Ok(issued)
    }

    pub async fn access_grants(&self) -> Vec<AccessGrant> {
        self.0.data.lock().await.grants.values().cloned().collect()
    }

    pub async fn revoke_access(&self, id: &str) -> Result<(), CoordinationError> {
        let mut data = self.0.data.lock().await;
        if !data.grants.values().any(|grant| grant.id == id) {
            return Err(CoordinationError::NotFound(id.into()));
        }
        data.grants
            .retain(|_, grant| grant.id != id && grant.parent_grant.as_deref() != Some(id));
        let result = self.persist(&mut data).await;
        drop(data);
        result
    }

    pub async fn authorize(&self, token: &str) -> Result<AccessScope, CoordinationError> {
        Ok(self.authorize_grant(token).await?.scope)
    }

    pub async fn authorize_grant(&self, token: &str) -> Result<AccessGrant, CoordinationError> {
        let data = self.0.data.lock().await;
        let grant = active_grant(&data, token)?;
        if let AccessScope::Guest { task_id } = &grant.scope {
            if !data.tasks.contains_key(task_id) {
                return Err(CoordinationError::Unauthorized);
            }
        }
        Ok(grant.clone())
    }

    pub async fn scoped_snapshot(
        &self,
        scope: &AccessScope,
    ) -> Result<CoordinationSnapshot, CoordinationError> {
        match scope {
            AccessScope::Owner => Ok(self.snapshot().await),
            AccessScope::Projects
            | AccessScope::ProjectUsage { .. }
            | AccessScope::ProjectUsageHistory { .. }
            | AccessScope::ProjectNames
            | AccessScope::ProjectSchedules { .. }
            | AccessScope::Keybindings { .. } => Err(CoordinationError::Unauthorized),
            AccessScope::Guest { task_id } => {
                let mut task = self.task(task_id).await?;
                task.approvals.clear();
                task.session_id = None;
                task.parent_id = None;
                task.source_context.clear();
                task.source_revision = None;
                task.work_item_origin = None;
                task.project_path.clear();
                task.working_path.clear();
                task.spec_id = None;
                task.removed_worktree = None;
                Ok(CoordinationSnapshot {
                    tasks: vec![task],
                    ..CoordinationSnapshot::default()
                })
            }
        }
    }

    pub async fn scoped_command(
        &self,
        scope: &AccessScope,
        command: CoordinationCommand,
    ) -> Result<CoordinationSnapshot, CoordinationError> {
        if *scope != AccessScope::Owner {
            return Err(CoordinationError::Unauthorized);
        }
        self.command(command).await
    }

    pub async fn propose(
        &self,
        scope: &AccessScope,
        text: String,
    ) -> Result<GuestProposal, CoordinationError> {
        validate_text(&text, "Guest message")?;
        let AccessScope::Guest { task_id } = scope else {
            return Err(invalid(
                "Use the owner's message control to send a task message.",
            ));
        };
        let mut data = self.0.data.lock().await;
        if !data.tasks.contains_key(task_id) {
            return Err(CoordinationError::Unauthorized);
        }
        let proposal = GuestProposal {
            id: ThreadId::new_v4(),
            task_id: task_id.clone(),
            text,
            at: EpochMs::now(),
        };
        data.proposals.insert(proposal.id.clone(), proposal.clone());
        self.persist(&mut data).await?;
        drop(data);
        Ok(proposal)
    }
}

fn record_grant(
    data: &mut Data,
    scope: AccessScope,
    expires_at: EpochMs,
    capabilities: ProjectCapabilities,
    parent_grant: Option<String>,
) -> IssuedAccess {
    // Two independently random UUIDs supply 244 bits of OS-backed entropy.
    let token = format!(
        "{}{}",
        bruhs_models::Uuid::new_v4().simple(),
        bruhs_models::Uuid::new_v4().simple()
    );
    let grant = AccessGrant {
        id: bruhs_models::Uuid::new_v4().to_string(),
        scope,
        provider_updates: capabilities.provider_updates,
        start_project_threads: capabilities.start_project_threads,
        approve_project_threads: capabilities.approve_project_threads,
        share_project_threads: capabilities.share_project_threads,
        parent_grant,
        expires_at,
    };
    data.grants.insert(digest(&token), grant.clone());
    IssuedAccess { grant, token }
}

fn digest(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

pub(super) fn active_grant<'a>(
    data: &'a Data,
    token: &str,
) -> Result<&'a AccessGrant, CoordinationError> {
    data.grants
        .get(&digest(token))
        .filter(|grant| grant.expires_at > EpochMs::now())
        .ok_or(CoordinationError::Unauthorized)
}
