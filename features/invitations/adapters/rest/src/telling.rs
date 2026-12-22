use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use email::EmailAddress;

use crate::InvitationChanges;
use eventsourcing::Version;
use invitations_core::{
    CatalogError, InvitationCatalog, InvitationId, InvitationSummary, InvitationTokenDigest,
    KnownProjects, ProjectLink, ProjectNames, ProjectParts, ProjectTrash, ProjectsError,
};
use live::{Broadcaster, Teller};
use time::OffsetDateTime;
use transacting::Transaction;

pub struct TellingInvitations {
    kept: Arc<dyn InvitationCatalog>,
    teller: Arc<Teller<InvitationChanges>>,
}

impl TellingInvitations {
    pub fn around(
        kept: Arc<dyn InvitationCatalog>,
        broadcaster: Broadcaster<InvitationChanges>,
    ) -> Self {
        Self {
            kept,
            teller: Arc::new(Teller::new(broadcaster)),
        }
    }

    pub(crate) async fn tell_invited_into(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        let invited = self.kept.open_into(project).await?;
        let (teller, of) = (self.teller.clone(), project.to_string());
        transaction.after_commit(async move {
            for to in invited {
                teller.tell(InvitationChanges(to), &of, ());
            }
        });

        Ok(())
    }
}

#[async_trait]
impl InvitationCatalog for TellingInvitations {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &InvitationSummary,
    ) -> Result<(), CatalogError> {
        self.kept.remember(transaction, summary).await?;
        let (teller, to, of) = (
            self.teller.clone(),
            summary.to.clone(),
            summary.id.to_string(),
        );
        transaction.after_commit(async move {
            teller.tell(InvitationChanges(to), &of, ());
        });

        Ok(())
    }

    async fn listed_after(
        &self,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        self.kept.listed_after(after, at_most).await
    }

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError> {
        self.kept.in_project_after(project, after, at_most).await
    }

    async fn open_to(&self, to: &EmailAddress) -> Result<Vec<InvitationSummary>, CatalogError> {
        self.kept.open_to(to).await
    }

    async fn with_digest(
        &self,
        digest: &InvitationTokenDigest,
    ) -> Result<Option<InvitationSummary>, CatalogError> {
        self.kept.with_digest(digest).await
    }

    async fn due_for_retiring(
        &self,
        now: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError> {
        self.kept.due_for_retiring(now, at_most).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.forget(transaction, invitation, at).await
    }

    async fn forget_invitation_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.kept
            .forget_invitation_tombstones_laid_before(transaction, before, at_most)
            .await
    }

    async fn open_into(&self, project: &ProjectLink) -> Result<Vec<EmailAddress>, CatalogError> {
        self.kept.open_into(project).await
    }
}

/// What invitations keeps of the projects, telling those invited into a project once its name or trash state changes.
/// So an invitation listed to them shows the project as it stands.
pub struct TellingProjects {
    kept: ProjectParts,
    invitations: Arc<TellingInvitations>,
}

impl TellingProjects {
    pub fn around(kept: ProjectParts, invitations: Arc<TellingInvitations>) -> Self {
        Self { kept, invitations }
    }

    async fn tell_invited_into(
        &self,
        transaction: &mut Transaction,
        project: &str,
    ) -> Result<(), ProjectsError> {
        self.invitations
            .tell_invited_into(transaction, &ProjectLink::from(project))
            .await
            .map_err(ProjectsError::backend)
    }
}

#[async_trait]
impl KnownProjects for TellingProjects {
    async fn remember_name(
        &self,
        transaction: &mut Transaction,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.kept
            .kept
            .remember_name(transaction, project, name, version)
            .await?;
        self.tell_invited_into(transaction, project).await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), ProjectsError> {
        self.kept
            .kept
            .remember_trash(transaction, project, in_the_trash, version)
            .await?;
        self.tell_invited_into(transaction, project).await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ProjectsError> {
        self.kept.kept.forget(transaction, project, at).await
    }

    async fn deleted_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        self.kept.kept.deleted_among(within, projects).await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ProjectsError> {
        self.kept
            .kept
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }
}

#[async_trait]
impl ProjectNames for TellingProjects {
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError> {
        self.kept.names.names_of(within, projects).await
    }
}

#[async_trait]
impl ProjectTrash for TellingProjects {
    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError> {
        self.kept.trash.in_the_trash_among(within, projects).await
    }
}
