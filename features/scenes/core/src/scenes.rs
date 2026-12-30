use std::collections::BTreeSet;
use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use belongings::Belongings;
use clock::Clock;
use eventsourcing::{Agent, Standing, Version};
use limits::Limit;
use projects_support::{KeepsProjects, KnownProjects};
use quotation::QuotationMarks;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};
use trash_keeping::{KEPT_IN_THE_TRASH_FOR, Trash};

use crate::service::SceneService;
use crate::{
    Block, Page, ProjectLink, QuotationRestyling, QuotationRestylingProgress,
    QuotationRestylingTasks, Scene, SceneCatalog, SceneEntry, SceneId, SceneRestyler, SceneStore,
    SceneSummary, SceneTitle, ScenesError, StoreError,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Author,
    Reader,
    Stranger,
}

/// The ideas one scene links to.
pub const IDEA_LINKS_PER_SCENE: Limit = Limit::of("ideas linked to one scene", 500);

/// The kind scenes are kept in the trash as.
pub const KIND: &str = "scene";

/// What scenes keeps of its own: its scenes, its list, its restyling tasks,
/// the trash deleted scenes wait in, and the transactions they are written in.
pub struct SceneStores {
    pub store: Arc<dyn SceneStore>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn SceneCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub tasks: Arc<dyn QuotationRestylingTasks>,
    pub trash: Arc<dyn Trash>,
}

/// What scenes keeps from other features' messages: what the scenes belong to, which projects were deleted, and access.
pub struct Remembered {
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
}

#[derive(Clone)]
pub struct ScenesCore {
    service: SceneService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn SceneCatalog>,
    tombstones: Arc<dyn Tombstones>,
    tasks: Arc<dyn QuotationRestylingTasks>,
    trash: Arc<dyn Trash>,
    belongings: Arc<dyn Belongings>,
    projects: Arc<dyn KnownProjects>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

const IDEA: &str = "idea";
const PROJECT: &str = "project";

impl ScenesCore {
    pub fn new(
        stores: SceneStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let SceneStores {
            store,
            transactions,
            catalog,
            tombstones,
            tasks,
            trash,
        } = stores;
        let Remembered {
            belongings,
            projects,
            access,
        } = remembered;

        Self {
            service: SceneService::new(store, clock.clone()),
            transactions,
            catalog,
            tombstones,
            tasks,
            trash,
            belongings,
            projects,
            access,
            authorizer,
            clock,
        }
    }

    /// Limits how many scenes one project may hold.
    pub fn keeping_scenes_each_project(self, most: usize) -> Self {
        Self {
            service: self.service.keeping_scenes_each_project(most),
            ..self
        }
    }

    pub async fn create(&self, project: &str, agent: &Agent) -> Result<Scene, ScenesError> {
        let link = ProjectLink::from(project);
        self.assert_may(agent, Act::Write, &link, || ScenesError::ProjectNotThere)
            .await?;
        transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_still_there(transaction, &link).await?;
            self.service.create(transaction, project).await
        })
    }

    pub async fn read(&self, id: &str, agent: &Agent) -> Result<Standing<Scene>, ScenesError> {
        let version = Version::of(self.service.version_of(id).await?);
        let scene = self.service.open(id).await?;
        self.assert_may(agent, Act::Read, scene.project(), || not_there(&scene))
            .await?;
        if self.service.trashed_until(None, id).await?.is_some() {
            return Err(ScenesError::Trashed);
        }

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

        let version = transactions::retrying!(&*self.transactions, |transaction| {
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
        self.assert_room_for_the_link(id, idea).await?;

        let version = transactions::retrying!(&*self.transactions, |transaction| {
            self.service.link(transaction, id, idea, expected).await
        })?;

        self.as_of(id, version).await
    }

    /// Refuses linking an idea to a scene that links as many as it may, unless it links this one already.
    /// The scene is read before the change, so two links at once may pass the limit by one.
    async fn assert_room_for_the_link(&self, id: &str, idea: &str) -> Result<(), ScenesError> {
        let scene = self.service.open(id).await?;
        if scene.ideas().iter().any(|linked| linked.as_str() == idea) {
            return Ok(());
        }

        Ok(IDEA_LINKS_PER_SCENE.assert_room_for(1, scene.ideas().len())?)
    }

    pub async fn unlink(
        &self,
        id: &str,
        idea: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Scene>, ScenesError> {
        self.assert_may_write(id, agent).await?;

        let version = transactions::retrying!(&*self.transactions, |transaction| {
            self.service.unlink(transaction, id, idea, expected).await
        })?;

        self.as_of(id, version).await
    }

    /// Puts a scene into the project's trash, from where it can be restored for a while.
    /// The outline keeps its place, so it goes back there when it is restored.
    pub async fn trash(
        &self,
        id: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), ScenesError> {
        self.assert_may_write(id, agent).await?;
        let until = self.clock.now() + KEPT_IN_THE_TRASH_FOR;

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                let until = self
                    .service
                    .trash(transaction, id, until, expected, agent.account())
                    .await?;
                self.trash.put_into(transaction, KIND, id, until).await?;

                Ok::<_, ScenesError>(())
            }
        )
    }

    /// Takes a scene out of the trash, back to its place in the outline.
    pub async fn restore(&self, id: &str, agent: &Agent) -> Result<(), ScenesError> {
        self.assert_may_write(id, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.restore(transaction, id).await?;
            self.trash.take_out(transaction, KIND, id).await?;

            Ok::<_, ScenesError>(())
        })
    }

    /// Deletes a scene in the trash for good, before its time there is over.
    pub async fn purge_now(&self, id: &str, agent: &Agent) -> Result<(), ScenesError> {
        self.assert_may_write(id, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.assert_in_the_trash(transaction, id).await?;
            self.service.delete(transaction, id).await?;
            self.trash.take_out(transaction, KIND, id).await?;

            Ok(())
        })
    }

    /// Deletes a scene for good once its time in the trash is over, and takes it out of the trash.
    /// A scene already deleted with its project, or restored meanwhile, counts as done.
    /// A scene put into the trash again since it fell due is left there, until its new time is over.
    pub async fn purge(&self, id: &str) -> Result<(), ScenesError> {
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            match self
                .service
                .trashed_until(Some(&mut *transaction), id)
                .await
            {
                Ok(Some(until)) => {
                    if until > now {
                        return Ok(());
                    }
                    self.service.delete(transaction, id).await?;
                }
                Ok(None) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
                Err(failure) => return Err(failure),
            }
            self.trash.take_out(transaction, KIND, id).await?;

            Ok(())
        })
    }

    /// Deletes a scene for good, whether it lies in the trash or not.
    async fn delete_for_good(&self, id: &str) -> Result<(), ScenesError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.service.delete(transaction, id).await?;
            self.trash.take_out(transaction, KIND, id).await?;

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
        Ok(self.authorizer.may(None, agent, Act::Read, project).await?)
    }

    pub fn watch_access(&self, project: &str) -> AccessWatch {
        self.authorizer.watch_access(project)
    }

    pub async fn access(&self, scene: &Scene, agent: &Agent) -> Result<Access, ScenesError> {
        let project = scene.project().as_str();

        match self
            .authorizer
            .verdict(None, agent, Act::Write, project)
            .await?
        {
            Verdict::Allowed => Ok(Access::Author),
            Verdict::ReadOnly => Ok(Access::Reader),
            Verdict::NotThere => Ok(Access::Stranger),
        }
    }

    /// Opens a scene to be written in live. A scene in the trash is not there to be written in.
    pub async fn open(&self, id: &str) -> Result<Scene, ScenesError> {
        let scene = self.service.open(id).await?;
        if self.service.trashed_until(None, id).await?.is_some() {
            return Err(ScenesError::Store(StoreError::NotFound(scene.id())));
        }

        Ok(scene)
    }

    pub async fn apply(&self, id: &str, update: &[u8]) -> Result<(), ScenesError> {
        transactions::retrying!(&*self.transactions, |transaction| {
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
        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .announce_word_count(transaction, id, words, as_of)
                .await?;
            if let Some(opening) = opening {
                self.service
                    .announce_opening(transaction, id, opening, as_of)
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
            match self.delete_for_good(&scene.to_string()).await {
                Ok(()) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
                Err(refused) => return Err(refused),
            }
        }
        if batch.len() < at_most {
            let project = ProjectLink::from(project);
            transactions::retrying!(&*self.transactions, |transaction| {
                self.tasks.forget(transaction, &project).await?;

                Ok::<_, ScenesError>(())
            })?;
        }

        Ok(batch)
    }

    /// Unlinks a deleted idea from every scene, and forgets which project it belonged to.
    pub async fn unlink_everywhere(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
            match restyler
                .restyle(*scene, restyling.style, restyling.change)
                .await
            {
                Ok(_) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
                Err(refused) => return Err(refused),
            }
        }

        let finished = batch.len() < at_most;
        let reached = batch
            .last()
            .map(ToString::to_string)
            .or_else(|| restyling.after.clone());
        let counted = transactions::retrying!(&*self.transactions, |transaction| {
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

    /// Restyles a scene that lies in the trash straight in the store, as nobody writes in it live.
    /// So it has the project's marks once it is restored.
    /// A scene not in the trash is refused as such, to be restyled live instead.
    /// Returns whether it was restyled, which it is not if it already took this change or a newer one.
    pub async fn restyle_in_the_trash(
        &self,
        scene: SceneId,
        style: QuotationMarks,
        change: u64,
    ) -> Result<bool, ScenesError> {
        let id = scene.to_string();
        if self.service.trashed_until(None, &id).await?.is_none() {
            return Err(ScenesError::NotTrashed);
        }
        let resting = self.service.open(&id).await?;
        let Some(update) = resting.restyled(style, change) else {
            return Ok(false);
        };
        transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .apply_in_the_trash(transaction, scene, &update)
                .await
        })?;

        Ok(true)
    }

    pub async fn catalogue_scene(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
        transactions::joining!(&*self.transactions, within, |transaction| {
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
        version: u64,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .note_opening(
                    transaction,
                    scene.parse()?,
                    &ProjectLink::from(project),
                    opening,
                    version,
                )
                .await?;

            Ok(())
        })
    }

    /// Notes in the catalog whether a scene lies in the trash, as of the version the scene was at.
    pub async fn catalogue_trashing(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .note_trashing(
                    transaction,
                    scene.parse()?,
                    &ProjectLink::from(project),
                    in_the_trash,
                    version,
                )
                .await?;

            Ok(())
        })
    }

    pub async fn forget_scene(
        &self,
        within: Option<&mut Transaction>,
        scene: &str,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget(transaction, scene.parse()?, &ProjectLink::from(project), at)
                .await?;

            Ok(())
        })
    }

    /// The ids of every scene held, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn scene_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, ScenesError> {
        let after = after.map(str::parse).transpose()?;

        self.service.ids_after(after, at_most).await
    }

    /// The ids of every scene catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<SceneId>, ScenesError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many scenes are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, ScenesError> {
        Ok(self.catalog.count().await?)
    }

    /// Writes a scene's entry in the catalog whole again from what the store holds, for a rebuild.
    /// A scene the store holds no longer is forgotten.
    /// The versions are read before the scene, so a change made meanwhile is written at an older version
    /// and its own message still writes it again.
    pub async fn recatalogue(&self, scene: &str) -> Result<(), ScenesError> {
        let id: SceneId = scene.parse()?;
        let entry = match self.entry_of(id).await {
            Ok(entry) => Some(entry),
            Err(ScenesError::Store(StoreError::NotFound(_))) => None,
            Err(other) => return Err(other),
        };
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            match &entry {
                Some(entry) => self.catalog.rewrite(transaction, entry).await?,
                None => {
                    self.catalog.forget_gone(transaction, id, now).await?;
                }
            }

            Ok(())
        })
    }

    async fn entry_of(&self, id: SceneId) -> Result<SceneEntry, ScenesError> {
        let scene = id.to_string();
        let version = self.service.version_of(&scene).await?;
        let prose_version = self.service.prose_version_of(&scene).await?;
        let loaded = self.service.open(&scene).await?;
        let in_the_trash = self.service.trashed_until(None, &scene).await?.is_some();

        Ok(SceneEntry {
            id,
            project: loaded.project().clone(),
            title: loaded.title().clone(),
            opening: loaded.opening(),
            in_the_trash,
            version,
            prose_version,
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, ScenesError> {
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

        transactions::retrying!(&*self.transactions, |transaction| {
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
            .projects
            .is_deleted(Some(&mut *transaction), project.as_str())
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
        match self
            .authorizer
            .verdict(None, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(ScenesError::NotAnAuthor),
            Verdict::NotThere => Err(otherwise()),
        }
    }
}

/// The stored roles decide who may read and write the project's scenes.
impl KeepsAccess for ScenesCore {
    type Refused = ScenesError;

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

impl KeepsProjects for ScenesCore {
    type Refused = ScenesError;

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

#[async_trait::async_trait]
impl ideas_support::HearsIdeaProjects for ScenesCore {
    type Refused = ScenesError;

    /// Stores which project an idea belongs to, so that no scene of another project can link it.
    async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), ScenesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.belongings
                .remember(transaction, IDEA, idea, PROJECT, project)
                .await?;

            Ok(())
        })
    }
}
