use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use belongings::Belongings;
use clock::Clock;
use eventsourcing::{Agent, EventStore, ServiceError, Standing, Version};
use projects_support::{KeepsProjects, KnownProjects};
use registry::Registry;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::{OutlineCatalog, OutlineSummary};
use crate::error::OutlinesError;
use crate::id::{OutlineId, SectionId};
use crate::outline::{
    Attachment, Outline, OutlineCommand, OutlineError, OutlineEvent, ProjectLink, REMEMBERED_FOR,
};
use crate::service::{self, Added, Changed, Open, OutlineService};
use crate::title::SectionTitle;

/// What outline keeps of its own: its events, its list, its claims, and the transactions they are written in.
pub struct OutlineStores {
    pub store: Arc<dyn EventStore<OutlineEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn OutlineCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub registry: Arc<dyn Registry>,
}

/// What outline keeps from other features' messages: what the scenes belong to, which projects were deleted, and access.
pub struct Remembered {
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
}

#[derive(Clone)]
pub struct OutlinesCore {
    clock: Arc<dyn Clock>,
    service: OutlineService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn OutlineCatalog>,
    tombstones: Arc<dyn Tombstones>,
    belongings: Arc<dyn Belongings>,
    projects: Arc<dyn KnownProjects>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
}

const PROJECT: &str = "project";

impl OutlinesCore {
    pub fn new(
        stores: OutlineStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let OutlineStores {
            store,
            transactions,
            catalog,
            tombstones,
            registry,
        } = stores;
        let Remembered {
            belongings,
            projects,
            access,
        } = remembered;

        Self {
            service: OutlineService::new(store, registry, clock.clone()),
            transactions,
            clock,
            catalog,
            tombstones,
            belongings,
            projects,
            access,
            authorizer,
        }
    }

    pub async fn open(&self, project: &str, agent: &Agent) -> Result<Open, OutlinesError> {
        let project = ProjectLink::from(project);
        self.assert_may(None, agent, Act::Read, &project, || {
            OutlinesError::ProjectNotThere
        })
        .await?;
        let id = transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_not_deleted(transaction, &project)
                .await?;
            self.service.claim(transaction, &project, agent).await
        })?;

        Ok(Open {
            id,
            standing: self.service.latest(None, &id).await?,
        })
    }

    pub async fn read(
        &self,
        outline: &str,
        agent: &Agent,
    ) -> Result<Standing<Outline>, OutlinesError> {
        let outline: OutlineId = outline.parse()?;
        let standing = self.service.latest(None, &outline).await?;
        self.assert_may(None, agent, Act::Read, standing.state.project(), || {
            service::not_found(&outline)
        })
        .await?;

        Ok(standing)
    }

    /// The outline as it stands now, read in the transaction given, without asking who wants to know.
    /// Only the system reads this, to tell other features the outline's shape.
    pub async fn standing(
        &self,
        transaction: &mut Transaction,
        outline: &OutlineId,
    ) -> Result<Standing<Outline>, OutlinesError> {
        self.service.latest(Some(&mut *transaction), outline).await
    }

    pub async fn watch_access(&self, outline: &str) -> Result<AccessWatch, OutlinesError> {
        let outline: OutlineId = outline.parse()?;
        let standing = self.service.latest(None, &outline).await?;

        Ok(self
            .authorizer
            .watch_access(standing.state.project().as_str()))
    }

    pub async fn add(
        &self,
        outline: &str,
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: SectionTitle,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Added, OutlinesError> {
        let section = self.service.new_section();
        let changed = self
            .write(
                outline,
                OutlineCommand::Add {
                    section,
                    under,
                    after,
                    title,
                },
                expected,
                agent,
            )
            .await?;

        Ok(Added {
            section,
            since: changed.since,
            version: changed.version,
            standing: changed.standing,
        })
    }

    pub async fn retitle(
        &self,
        outline: &str,
        section: SectionId,
        title: SectionTitle,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(
            outline,
            OutlineCommand::Retitle { section, title },
            expected,
            agent,
        )
        .await
    }

    pub async fn place(
        &self,
        outline: &str,
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(
            outline,
            OutlineCommand::Move {
                section,
                under,
                after,
            },
            expected,
            agent,
        )
        .await
    }

    pub async fn promote(
        &self,
        outline: &str,
        section: SectionId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(
            outline,
            OutlineCommand::Promote { section },
            expected,
            agent,
        )
        .await
    }

    pub async fn demote(
        &self,
        outline: &str,
        section: SectionId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(outline, OutlineCommand::Demote { section }, expected, agent)
            .await
    }

    pub async fn remove(
        &self,
        outline: &str,
        section: SectionId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(outline, OutlineCommand::Remove { section }, expected, agent)
            .await
    }

    /// Puts a removed section back with its id, refused like an attaching where something to attach
    /// belongs to another project.
    pub async fn restore(
        &self,
        outline: &str,
        section: SectionId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        let at = self.clock.now();
        self.write(
            outline,
            OutlineCommand::Restore { section, at },
            expected,
            agent,
        )
        .await
    }

    pub async fn attach(
        &self,
        outline: &str,
        attachment: Attachment,
        to: SectionId,
        after: Option<Attachment>,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        let outline: OutlineId = outline.parse()?;
        let project = self
            .service
            .latest(None, &outline)
            .await?
            .state
            .project()
            .clone();
        self.assert_may(None, agent, Act::Write, &project, || {
            service::not_found(&outline)
        })
        .await?;
        self.assert_not_of_another_project(&attachment, &project)
            .await?;

        self.carry_out(
            &outline,
            OutlineCommand::Attach {
                attachment,
                to,
                after,
            },
            expected,
            agent,
        )
        .await
    }

    pub async fn detach(
        &self,
        outline: &str,
        attachment: Attachment,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        self.write(
            outline,
            OutlineCommand::Detach { attachment },
            expected,
            agent,
        )
        .await
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        outline: &OutlineId,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .service
                .latest(Some(&mut *transaction), outline)
                .await?;
            if standing.state.is_discarded() {
                self.catalog
                    .forget(transaction, outline, self.clock.now())
                    .await?;
            } else {
                self.catalog
                    .remember(transaction, &OutlineSummary::of(*outline, &standing.state))
                    .await?;
                self.catalog
                    .removed_since(transaction, *outline, standing.state.oldest_removal())
                    .await?;
            }

            Ok(())
        })
    }

    pub async fn index_attachments(
        &self,
        within: Option<&mut Transaction>,
        outline: &OutlineId,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .service
                .latest(Some(&mut *transaction), outline)
                .await?;
            let holding = if standing.state.is_discarded() {
                Vec::new()
            } else {
                standing.state.attachments()
            };
            self.catalog
                .holds(transaction, *outline, standing.version.count(), &holding)
                .await?;

            Ok(())
        })
    }

    /// Stores which project an idea or a scene belongs to, so that no outline of another project can attach it.
    pub async fn remember_attachment_project(
        &self,
        within: Option<&mut Transaction>,
        attachment: &Attachment,
        project: &str,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.belongings
                .remember(
                    transaction,
                    kind_of(attachment),
                    attachment.as_str(),
                    PROJECT,
                    project,
                )
                .await?;

            Ok(())
        })
    }

    /// The ids of every outline recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn outline_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<OutlineId>, OutlinesError> {
        let after: Option<OutlineId> = after.map(str::parse).transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// The ids of every outline catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<OutlineId>, OutlinesError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many outlines are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, OutlinesError> {
        Ok(self.catalog.count().await?)
    }

    /// Catalogues an outline again from its stream, with what it holds, for a rebuild.
    /// An outline whose stream is gone is forgotten, with the version it was indexed at.
    pub async fn recatalogue(&self, outline: &str) -> Result<(), OutlinesError> {
        let id: OutlineId = outline.parse()?;
        let recorded = self.service.latest_if_any(&id).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(&mut *transaction), &id).await?;
                self.index_attachments(Some(transaction), &id).await?;
            } else {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
                self.catalog.forget_index_version(transaction, id).await?;
            }

            Ok::<_, OutlinesError>(())
        })
    }

    pub async fn lay_tombstone(
        &self,
        within: Option<&mut Transaction>,
        gone: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog.lay_tombstone(transaction, gone, at).await?;
            self.belongings
                .forget(transaction, kind_of(gone), gone.as_str(), at)
                .await?;

            Ok(())
        })
    }

    pub async fn let_go_everywhere(
        &self,
        within: Option<&mut Transaction>,
        gone: &Attachment,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            for outline in self.catalog.outlines_holding(transaction, gone).await? {
                self.let_go(transaction, outline, gone).await?;
            }

            Ok(())
        })
    }

    pub async fn let_go_of_the_gone(
        &self,
        within: Option<&mut Transaction>,
        outline: &OutlineId,
    ) -> Result<(), OutlinesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let still_attached = self
                .service
                .latest(Some(&mut *transaction), outline)
                .await?
                .state
                .attachments();
            let Some(gone) = self
                .catalog
                .held_though_tombstoned(transaction, *outline)
                .await?
                .into_iter()
                .find(|attachment| still_attached.contains(attachment))
            else {
                return Ok(());
            };
            self.let_go(transaction, *outline, &gone).await?;

            Ok(())
        })
    }

    pub async fn sweep(&self, project: &str) -> Result<(), OutlinesError> {
        let Some(outline) = self.service.outline_of(&ProjectLink::from(project)).await? else {
            return Ok(());
        };

        self.discard_as_the_system(&outline).await
    }

    async fn discard_as_the_system(&self, outline: &OutlineId) -> Result<(), OutlinesError> {
        let Some(standing) = self.service.latest_if_any(outline).await? else {
            return Ok(());
        };
        self.assert_may(
            None,
            &Agent::System,
            Act::Write,
            standing.state.project(),
            || service::not_found(outline),
        )
        .await?;
        let discarded = transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .carry_out_if_any(
                    transaction,
                    outline,
                    OutlineCommand::Discard,
                    &Agent::System,
                )
                .await
        });

        match discarded {
            Err(OutlinesError::Events(ServiceError::Refused(OutlineError::Discarded))) => Ok(()),
            carried_out => carried_out,
        }
    }

    /// Has the outlines forget the sections they removed long enough ago, at most `at_most` outlines,
    /// those that removed one first coming first, and compacts their events, so the titles are gone.
    /// Each is catalogued again, which also mends one whose section came back meanwhile,
    /// as the catalog does not hear sections added. Tells how many outlines it looked at.
    pub async fn forget_removed_sections(&self, at_most: usize) -> Result<u64, OutlinesError> {
        let now = self.clock.now();
        let due = self
            .catalog
            .removed_by(now - REMEMBERED_FOR, at_most)
            .await?;
        for outline in &due {
            let forgotten = transactions::retrying!(&*self.transactions, |transaction| {
                self.service
                    .forget_removed(transaction, outline, now)
                    .await?;
                self.catalogue(Some(transaction), outline).await
            });
            match forgotten {
                Err(OutlinesError::Events(ServiceError::Refused(OutlineError::Discarded))) => {
                    self.catalogue(None, outline).await?
                }
                carried_out => carried_out?,
            }
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
    }

    /// Forgets whole the outlines discarded before the time given, at most `at_most` of them:
    /// their events, the mark of when they ended and the version they were indexed at.
    /// Tells how many it looked at.
    pub async fn forget_ended_outlines(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, OutlinesError> {
        let due = self.service.ended_before(before, at_most).await?;
        for outline in &due {
            transactions::retrying!(&*self.transactions, |transaction| {
                if self
                    .service
                    .forget_if_ended_before(transaction, *outline, before)
                    .await?
                {
                    self.catalog
                        .forget_index_version(transaction, *outline)
                        .await?;
                }

                Ok::<_, OutlinesError>(())
            })?;
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, OutlinesError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }

    async fn let_go(
        &self,
        transaction: &mut Transaction,
        outline: OutlineId,
        gone: &Attachment,
    ) -> Result<(), OutlinesError> {
        let standing = self
            .service
            .latest(Some(&mut *transaction), &outline)
            .await?;
        self.assert_may(
            Some(&mut *transaction),
            &Agent::System,
            Act::Write,
            standing.state.project(),
            || service::not_found(&outline),
        )
        .await?;
        match self
            .service
            .carry_out(
                transaction,
                &outline,
                OutlineCommand::Detach {
                    attachment: gone.clone(),
                },
                None,
                &Agent::System,
            )
            .await
        {
            Ok(_)
            | Err(OutlinesError::Events(ServiceError::Refused(
                OutlineError::NotAttached | OutlineError::Discarded,
            ))) => Ok(()),
            Err(refused) => Err(refused),
        }
    }

    async fn write(
        &self,
        outline: &str,
        command: OutlineCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        let outline: OutlineId = outline.parse()?;
        self.assert_may_write(&outline, agent).await?;

        self.carry_out(&outline, command, expected, agent).await
    }

    async fn carry_out(
        &self,
        outline: &OutlineId,
        command: OutlineCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Changed, OutlinesError> {
        let landed = transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .carry_out(transaction, outline, command.clone(), expected, agent)
                    .await
            }
        )?;

        Ok(Changed {
            since: Version::of(
                landed.version.count()
                    - u64::try_from(landed.events.len())
                        .expect("a command appends a handful of events"),
            ),
            version: landed.version,
            attachments_changed_in: service::attachments_changed_in(&landed),
            standing: self.service.latest(None, outline).await?,
        })
    }

    /// Refuses unless the agent may write the project the outline belongs to.
    /// To anyone who may not even read it, the outline is not there.
    async fn assert_may_write(
        &self,
        outline: &OutlineId,
        agent: &Agent,
    ) -> Result<(), OutlinesError> {
        let standing = self.service.latest(None, outline).await?;

        self.assert_may(None, agent, Act::Write, standing.state.project(), || {
            service::not_found(outline)
        })
        .await
    }

    /// Refuses where the project was deleted, as its tombstone tells within the transaction.
    async fn assert_project_not_deleted(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), OutlinesError> {
        if self
            .projects
            .is_deleted(Some(&mut *transaction), project.as_str())
            .await?
        {
            return Err(OutlinesError::ProjectNotThere);
        }

        Ok(())
    }

    /// Refuses an idea or a scene known to belong to another project than the outline's.
    async fn assert_not_of_another_project(
        &self,
        attachment: &Attachment,
        project: &ProjectLink,
    ) -> Result<(), OutlinesError> {
        if self
            .belongings
            .owner_of(kind_of(attachment), attachment.as_str(), PROJECT)
            .await?
            .is_some_and(|known| known != project.as_str())
        {
            return Err(OutlinesError::AttachmentNotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may do the act on the project: a member who may only read it is no author,
    /// and anyone else is refused as `otherwise` says.
    async fn assert_may(
        &self,
        within: Option<&mut Transaction>,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        otherwise: impl FnOnce() -> OutlinesError,
    ) -> Result<(), OutlinesError> {
        match self
            .authorizer
            .verdict(within, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(OutlinesError::NotAnAuthor),
            Verdict::NotThere => Err(otherwise()),
        }
    }
}

/// The stored roles decide who may see and change the project's outline.
impl KeepsAccess for OutlinesCore {
    type Refused = OutlinesError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

impl KeepsProjects for OutlinesCore {
    type Refused = OutlinesError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

fn kind_of(attachment: &Attachment) -> &'static str {
    match attachment {
        Attachment::Idea(_) => "idea",
        Attachment::Scene(_) => "scene",
    }
}

#[async_trait::async_trait]
impl ideas_support::HearsIdeaProjects for OutlinesCore {
    type Refused = OutlinesError;

    /// Stores which project an idea belongs to, so that no outline of another project can attach it.
    async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), OutlinesError> {
        self.remember_attachment_project(within, &Attachment::idea(idea), project)
            .await
    }
}
