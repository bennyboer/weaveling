use std::collections::BTreeSet;
use std::sync::Arc;

use access::{HearsAccess, KeptAccess, Role};
use async_trait::async_trait;
use authorizing::{AccessWatch, Act, Authorizer};
use belonging::Belongings;
use clock::Clock;
use eventsourcing::{AccountId, Agent, Standing, Version};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::service::SceneService;
use crate::{
    Block, Page, ProjectLink, QuotationRestyling, QuotationRestylingProgress,
    QuotationRestylingTasks, Scene, SceneCatalog, SceneId, SceneRestyler, SceneStore, SceneSummary,
    SceneTitle, ScenesError, StoreError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Author,
    Reader,
    Stranger,
}

#[derive(Clone)]
pub struct ScenesCore {
    service: SceneService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn SceneCatalog>,
    tasks: Arc<dyn QuotationRestylingTasks>,
    belongings: Arc<dyn Belongings>,
    access: KeptAccess,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

const IDEA: &str = "idea";
const PROJECT: &str = "project";

impl ScenesCore {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<dyn SceneStore>,
        transactions: Arc<dyn Transactions>,
        catalog: Arc<dyn SceneCatalog>,
        tasks: Arc<dyn QuotationRestylingTasks>,
        belongings: Arc<dyn Belongings>,
        access: KeptAccess,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            service: SceneService::new(store, clock.clone()),
            transactions,
            catalog,
            tasks,
            belongings,
            access,
            authorizer,
            clock,
        }
    }

    pub async fn create(&self, project: &str, agent: &Agent) -> Result<Scene, ScenesError> {
        let link = ProjectLink::from(project);
        self.assert_may(agent, Act::Write, &link, || ScenesError::ProjectNotThere)
            .await?;
        transacting::retrying!(&*self.transactions, |transaction| {
            self.assert_project_still_there(transaction, &link).await?;
            self.service.create(transaction, project).await
        })
    }

    pub async fn read(&self, id: &str, agent: &Agent) -> Result<Standing<Scene>, ScenesError> {
        let version = Version::of(self.service.version_of(id).await?);
        let scene = self.service.open(id).await?;
        self.assert_may(agent, Act::Read, scene.project(), || not_there(&scene))
            .await?;

        Ok(Standing {
            state: scene,
            version,
        })
    }

    pub async fn retitle(
        &self,
        id: &str,
        title: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Scene>, ScenesError> {
        self.assert_may_write(id, agent).await?;

        let version = transacting::retrying!(&*self.transactions, |transaction| {
            self.service.retitle(transaction, id, title, expected).await
        })?;

        self.as_of(id, version).await
    }

    pub async fn link(
        &self,
        id: &str,
        idea: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Scene>, ScenesError> {
        let project = self.writable_project(id, agent).await?;
        self.assert_idea_of_no_other_project(idea, &project).await?;

        let version = transacting::retrying!(&*self.transactions, |transaction| {
            self.service.link(transaction, id, idea, expected).await
        })?;

        self.as_of(id, version).await
    }

    pub async fn unlink(
        &self,
        id: &str,
        idea: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Scene>, ScenesError> {
        self.assert_may_write(id, agent).await?;

        let version = transacting::retrying!(&*self.transactions, |transaction| {
            self.service.unlink(transaction, id, idea, expected).await
        })?;

        self.as_of(id, version).await
    }

    pub async fn delete(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), ScenesError> {
        self.assert_may_write(id, agent).await?;

        transacting::retrying!(&*self.transactions, |transaction| {
            self.service.delete(transaction, id, expected).await?;

            Ok(())
        })
    }

    async fn as_of(&self, id: &str, version: Version) -> Result<Standing<Scene>, ScenesError> {
        Ok(Standing {
            state: self.service.open(id).await?,
            version,
        })
    }

    pub async fn list(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
        agent: &Agent,
    ) -> Result<Vec<SceneSummary>, ScenesError> {
        self.assert_may_read(project, agent).await?;
        let project = ProjectLink::from(project);
        let after = after.map(str::parse).transpose()?;

        Ok(self
            .catalog
            .in_project_after(&project, after, at_most)
            .await?)
    }

    pub async fn restyling_progress(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Option<QuotationRestylingProgress>, ScenesError> {
        self.assert_may_read(project, agent).await?;
        let project = ProjectLink::from(project);

        Ok(self.tasks.progress(&project).await?)
    }

    pub async fn may_follow(&self, project: &str, agent: &Agent) -> Result<bool, ScenesError> {
        Ok(self.authorizer.may(agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    pub async fn access(&self, scene: &Scene, agent: &Agent) -> Result<Access, ScenesError> {
        let project = scene.project().as_str();

        if self.authorizer.may(agent, Act::Write, project).await? {
            Ok(Access::Author)
        } else if self.authorizer.may(agent, Act::Read, project).await? {
            Ok(Access::Reader)
        } else {
            Ok(Access::Stranger)
        }
    }

    pub async fn open(&self, id: &str) -> Result<Scene, ScenesError> {
        self.service.open(id).await
    }

    pub async fn apply(&self, id: &str, update: &[u8]) -> Result<(), ScenesError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.service.apply(transaction, id, update).await?;

            Ok(())
        })
    }

    pub async fn untold(&self, at_most: usize) -> Result<Vec<SceneId>, ScenesError> {
        self.service.untold(at_most).await
    }

    pub async fn prose_version_of(&self, id: &str) -> Result<u64, ScenesError> {
        self.service.prose_version_of(id).await
    }

    /// Tells what a scene holds, as read at the prose version `as_of`:
    /// its words, its opening if it changed, the assets it holds if they changed,
    /// and its text as a reader sees it if that changed.
    /// All of it lands in one transaction, together with clearing the scene's mark as untold.
    /// So either everything is told and the scene is no longer untold, or nothing is, and the next telling tries again.
    pub async fn announce_what_it_holds(
        &self,
        id: &str,
        words: usize,
        opening: Option<&str>,
        assets: Option<&BTreeSet<String>>,
        blocks: Option<&[Block]>,
        as_of: u64,
    ) -> Result<(), ScenesError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            self.service
                .announce_word_count(transaction, id, words, as_of)
                .await?;
            if let Some(opening) = opening {
                self.service
                    .announce_opening(transaction, id, opening)
                    .await?;
            }
            if let Some(assets) = assets {
                self.service
                    .announce_assets(transaction, id, assets, as_of)
                    .await?;
            }
            if let Some(blocks) = blocks {
                self.service
                    .announce_text(transaction, id, blocks, as_of)
                    .await?;
            }

            Ok(())
        })
    }

    pub async fn sweep(
        &self,
        project: &str,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, ScenesError> {
        let batch = self.service.in_project(project, after, at_most).await?;

        for scene in &batch {
            match self.delete(&scene.to_string(), None, &Agent::System).await {
                Ok(()) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
                Err(refused) => return Err(refused),
            }
        }

        Ok(batch)
    }

    /// Stores which project an idea belongs to, so that no scene of another project can link it.
    pub async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.belongings
                .remember(transaction, IDEA, idea, PROJECT, project)
                .await?;

            Ok(())
        })
    }

    /// Unlinks a discarded idea from every scene, and forgets which project it belonged to.
    pub async fn unlink_everywhere(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.service.unlink_everywhere(transaction, idea).await?;
            self.belongings.forget(transaction, IDEA, idea, at).await?;

            Ok(())
        })
    }

    pub async fn restyle(
        &self,
        restyling: &QuotationRestyling,
        at_most: usize,
        restyler: &dyn SceneRestyler,
    ) -> Result<Option<SceneId>, ScenesError> {
        let project = ProjectLink::from(restyling.project.as_str());
        match self.claim_page(&project, restyling, at_most).await? {
            Claimed::Page => {}
            Claimed::Passed(carried_on_from) => return Ok(carried_on_from),
            Claimed::Superseded => return Ok(None),
        }
        let batch = self
            .service
            .in_project(&restyling.project, restyling.after.as_deref(), at_most)
            .await?;

        for scene in &batch {
            match restyler.restyle(*scene, restyling.style).await {
                Ok(_) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
                Err(refused) => return Err(refused),
            }
        }

        let finished = batch.len() < at_most;
        let reached = batch
            .last()
            .map(ToString::to_string)
            .or_else(|| restyling.after.clone());
        let counted = transacting::retrying!(&*self.transactions, |transaction| {
            Ok::<_, ScenesError>(
                self.tasks
                    .progressed(
                        transaction,
                        &project,
                        restyling.change,
                        Page {
                            from: restyling.after.as_deref(),
                            to: reached.as_deref(),
                            done: in_count(batch.len()),
                        },
                        finished,
                    )
                    .await?,
            )
        })?;

        Ok(if counted && !finished {
            batch.last().copied()
        } else {
            None
        })
    }

    pub async fn catalogue_scene(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember(transaction, scene.parse()?, &ProjectLink::from(project))
                .await?;

            Ok(())
        })
    }

    pub async fn catalogue_title(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
        title: &str,
        version: u64,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .retitle(
                    transaction,
                    scene.parse()?,
                    &ProjectLink::from(project),
                    &SceneTitle::new(title)?,
                    version,
                )
                .await?;

            Ok(())
        })
    }

    pub async fn catalogue_opening(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
        opening: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .note_opening(
                    transaction,
                    scene.parse()?,
                    &ProjectLink::from(project),
                    opening,
                    at,
                )
                .await?;

            Ok(())
        })
    }

    pub async fn forget_scene(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog.forget(transaction, scene.parse()?, at).await?;

            Ok(())
        })
    }

    pub async fn lay_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_project_tombstone(transaction, &ProjectLink::from(project), at)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ScenesError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?
                + self
                    .belongings
                    .forget_tombstones_laid_before(transaction, before, at_most)
                    .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }

    async fn claim_page(
        &self,
        project: &ProjectLink,
        restyling: &QuotationRestyling,
        at_most: usize,
    ) -> Result<Claimed, ScenesError> {
        let total = match restyling.after {
            Some(_) => 0,
            None => self.scenes_in(&restyling.project, at_most).await?,
        };
        let after = restyling.after.as_deref();

        transacting::retrying!(&*self.transactions, |transaction| {
            let claimed = if self
                .tasks
                .begin(transaction, project, restyling.change, total, after)
                .await?
            {
                Claimed::Page
            } else {
                match self.tasks.standing(transaction, project).await? {
                    Some(standing) => {
                        if standing.change > restyling.change {
                            Claimed::Superseded
                        } else if standing.finished {
                            Claimed::Passed(None)
                        } else if standing.cursor.as_deref() == after {
                            Claimed::Page
                        } else {
                            Claimed::Passed(standing.cursor.as_deref().map(str::parse).transpose()?)
                        }
                    }
                    None => Claimed::Page,
                }
            };

            Ok(claimed)
        })
    }

    async fn scenes_in(&self, project: &str, at_most: usize) -> Result<u64, ScenesError> {
        let mut total = 0;
        let mut after: Option<String> = None;

        loop {
            let page = self
                .service
                .in_project(project, after.as_deref(), at_most)
                .await?;
            total += in_count(page.len());
            let Some(last) = page.last().filter(|_| page.len() == at_most) else {
                return Ok(total);
            };
            after = Some(last.to_string());
        }
    }

    /// Refuses unless the agent may read the project, as if it were not there.
    async fn assert_may_read(&self, project: &str, agent: &Agent) -> Result<(), ScenesError> {
        if self.may_follow(project, agent).await? {
            Ok(())
        } else {
            Err(ScenesError::ProjectNotThere)
        }
    }

    /// Refuses a project that has a tombstone, as it was deleted.
    async fn assert_project_still_there(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), ScenesError> {
        if self
            .catalog
            .has_project_tombstone_within(transaction, project)
            .await?
        {
            return Err(ScenesError::ProjectNotThere);
        }

        Ok(())
    }

    /// Refuses an idea known to belong to another project than the one given.
    async fn assert_idea_of_no_other_project(
        &self,
        idea: &str,
        project: &ProjectLink,
    ) -> Result<(), ScenesError> {
        if self
            .belongings
            .owner_of(IDEA, idea, PROJECT)
            .await?
            .is_some_and(|known| known != project.as_str())
        {
            return Err(ScenesError::IdeaNotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may write in the scene.
    async fn assert_may_write(&self, id: &str, agent: &Agent) -> Result<(), ScenesError> {
        self.writable_project(id, agent).await?;

        Ok(())
    }

    /// The project of a scene the agent may write in.
    async fn writable_project(&self, id: &str, agent: &Agent) -> Result<ProjectLink, ScenesError> {
        let scene = self.service.open(id).await?;
        self.assert_may(agent, Act::Write, scene.project(), || not_there(&scene))
            .await?;

        Ok(scene.project().clone())
    }

    /// Refuses unless the agent may act on the project: a reader who may not is no author,
    /// and to anyone else it is refused as `otherwise` says.
    async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        otherwise: impl FnOnce() -> ScenesError,
    ) -> Result<(), ScenesError> {
        if self.authorizer.may(agent, act, project.as_str()).await? {
            Ok(())
        } else if self
            .authorizer
            .may(agent, Act::Read, project.as_str())
            .await?
        {
            Err(ScenesError::NotAnAuthor)
        } else {
            Err(otherwise())
        }
    }
}

#[async_trait]
impl HearsAccess for ScenesCore {
    type Refused = ScenesError;

    /// Stores an account's role in a project, or that the account is no longer a member.
    /// The members feature reports this at a version.
    /// The stored roles decide who may read and write the project's scenes.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_role(
                    transaction,
                    project,
                    account,
                    version,
                    role,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, ScenesError>(())
        })
    }

    /// Stores that a project's members were disbanded because the project was deleted.
    /// After this, nobody is a member of the project.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_disbanded(transaction, project, version, self.clock.now())
                .await?;

            Ok::<_, ScenesError>(())
        })
    }

    /// Stores whether a project is in the trash, as the projects feature reported it at a version.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), ScenesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok::<_, ScenesError>(())
        })
    }
}

fn in_count(scenes: usize) -> u64 {
    u64::try_from(scenes).expect("a number of scenes fits 64 bits")
}

fn not_there(scene: &Scene) -> ScenesError {
    StoreError::NotFound(scene.id()).into()
}

enum Claimed {
    Page,
    Passed(Option<SceneId>),
    Superseded,
}
