use std::ops::Deref;

use scenes_core::{
    CatalogError, Page, ProjectLink, QuotationRestylingProgress, QuotationRestylingStanding,
    QuotationRestylingTaskError, QuotationRestylingTasks, SceneCatalog, SceneEntry, SceneId,
    SceneSummary, SceneTitle,
};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: SceneCatalog;
    type Tasks: QuotationRestylingTasks;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn tasks(&self) -> &Self::Tasks;

    fn transactions(&self) -> &dyn Transactions;

    fn tombstones(&self) -> &dyn Tombstones;

    fn committing_catalog(&self) -> Committing<'_, Self::Catalog> {
        Committing {
            kept: self.catalog(),
            transactions: self.transactions(),
            tombstones: self.tombstones(),
        }
    }

    fn committing_tasks(&self) -> Committing<'_, Self::Tasks> {
        Committing {
            kept: self.tasks(),
            transactions: self.transactions(),
            tombstones: self.tombstones(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, K> {
    kept: &'a K,
    transactions: &'a dyn Transactions,
    tombstones: &'a dyn Tombstones,
}

impl<K> Committing<'_, K> {
    async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn finished(transaction: Transaction) {
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
    }

    fn uncommitted(&self) -> &K {
        self.kept
    }
}

impl<K: SceneCatalog> Committing<'_, K> {
    async fn rewrite(&self, entry: &SceneEntry) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept.rewrite(&mut transaction, entry).await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn forget_gone(
        &self,
        id: SceneId,
        at: OffsetDateTime,
    ) -> Result<Option<ProjectLink>, CatalogError> {
        let mut transaction = self.begun().await;
        let project = self.kept.forget_gone(&mut transaction, id, at).await?;
        Self::finished(transaction).await;

        Ok(project)
    }

    async fn remember(&self, id: SceneId, project: &ProjectLink) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept.remember(&mut transaction, id, project).await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn retitle(
        &self,
        id: SceneId,
        project: &ProjectLink,
        title: &SceneTitle,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept
            .retitle(&mut transaction, id, project, title, version)
            .await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn note_opening(
        &self,
        id: SceneId,
        project: &ProjectLink,
        opening: &str,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept
            .note_opening(&mut transaction, id, project, opening, version)
            .await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn note_trashing(
        &self,
        id: SceneId,
        project: &ProjectLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept
            .note_trashing(&mut transaction, id, project, in_the_trash, version)
            .await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn forget(
        &self,
        id: SceneId,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept.forget(&mut transaction, id, project, at).await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        let mut transaction = self.begun().await;
        let forgotten = self
            .tombstones
            .forget_laid_before(&mut transaction, before, at_most)
            .await
            .map_err(CatalogError::backend)?;
        Self::finished(transaction).await;

        Ok(forgotten)
    }
}

impl<K: QuotationRestylingTasks> Committing<'_, K> {
    async fn begin(
        &self,
        project: &ProjectLink,
        change: u64,
        total: u64,
        cursor: Option<&str>,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let mut transaction = self.begun().await;
        let begun = self
            .kept
            .begin(&mut transaction, project, change, total, cursor)
            .await?;
        Self::finished(transaction).await;

        Ok(begun)
    }

    async fn standing(
        &self,
        project: &ProjectLink,
    ) -> Result<Option<QuotationRestylingStanding>, QuotationRestylingTaskError> {
        let mut transaction = self.begun().await;
        let standing = self.kept.standing(&mut transaction, project).await?;
        Self::finished(transaction).await;

        Ok(standing)
    }

    async fn progressed(
        &self,
        project: &ProjectLink,
        change: u64,
        page: Page<'_>,
        finished: bool,
    ) -> Result<bool, QuotationRestylingTaskError> {
        let mut transaction = self.begun().await;
        let counted = self
            .kept
            .progressed(&mut transaction, project, change, page, finished)
            .await?;
        Self::finished(transaction).await;

        Ok(counted)
    }

    async fn forget_task(&self, project: &ProjectLink) -> Result<(), QuotationRestylingTaskError> {
        let mut transaction = self.begun().await;
        self.kept.forget(&mut transaction, project).await?;
        Self::finished(transaction).await;

        Ok(())
    }
}

impl<K> Deref for Committing<'_, K> {
    type Target = K;

    fn deref(&self) -> &K {
        self.kept
    }
}

fn a_scene(made_at: i64) -> SceneId {
    SceneId::generate(clock::at(made_at))
}

fn a_project(named: &str) -> ProjectLink {
    ProjectLink::from(named)
}

fn a_title(saying: &str) -> SceneTitle {
    SceneTitle::new(saying).expect("a plain title is fine")
}

fn a_summary(id: SceneId, title: &str, opening: &str) -> SceneSummary {
    SceneSummary {
        id,
        project: a_project("project_1"),
        title: a_title(title),
        opening: opening.to_owned(),
    }
}

async fn remembered(catalog: &Committing<'_, impl SceneCatalog>, id: SceneId) {
    catalog
        .remember(id, &a_project("project_1"))
        .await
        .expect("remembering should succeed");
}

async fn retitled(
    catalog: &Committing<'_, impl SceneCatalog>,
    id: SceneId,
    title: &str,
    version: u64,
) {
    catalog
        .retitle(id, &a_project("project_1"), &a_title(title), version)
        .await
        .expect("retitling should succeed");
}

async fn opened(
    catalog: &Committing<'_, impl SceneCatalog>,
    id: SceneId,
    opening: &str,
    version: u64,
) {
    catalog
        .note_opening(id, &a_project("project_1"), opening, version)
        .await
        .expect("noting an opening should succeed");
}

async fn trashed(catalog: &Committing<'_, impl SceneCatalog>, id: SceneId, version: u64) {
    catalog
        .note_trashing(id, &a_project("project_1"), true, version)
        .await
        .expect("noting should succeed");
}

async fn restored(catalog: &Committing<'_, impl SceneCatalog>, id: SceneId, version: u64) {
    catalog
        .note_trashing(id, &a_project("project_1"), false, version)
        .await
        .expect("noting should succeed");
}

async fn forgotten(catalog: &Committing<'_, impl SceneCatalog>, id: SceneId) {
    forgotten_at(catalog, id, 10_000).await;
}

async fn forgotten_at(catalog: &Committing<'_, impl SceneCatalog>, id: SceneId, seconds: i64) {
    catalog
        .forget(id, &a_project("project_1"), clock::at(seconds))
        .await
        .expect("forgetting should succeed");
}

async fn forget_long_gone(
    catalog: &Committing<'_, impl SceneCatalog>,
    before_seconds: i64,
    at_most: u64,
) -> u64 {
    catalog
        .forget_tombstones_laid_before(clock::at(before_seconds), at_most)
        .await
        .expect("forgetting tombstones should succeed")
}

async fn listed(catalog: &Committing<'_, impl SceneCatalog>, project: &str) -> Vec<SceneSummary> {
    catalog
        .in_project_after(&a_project(project), None, 100)
        .await
        .expect("listing should succeed")
}

fn an_entry(id: SceneId, title: &str, opening: &str, version: u64) -> SceneEntry {
    SceneEntry {
        id,
        project: a_project("project_1"),
        title: a_title(title),
        opening: opening.to_owned(),
        in_the_trash: false,
        version,
        prose_version: version,
    }
}

async fn rewritten(catalog: &Committing<'_, impl SceneCatalog>, entry: &SceneEntry) {
    catalog
        .rewrite(entry)
        .await
        .expect("rewriting should succeed");
}

pub async fn a_rewrite_writes_a_scene_never_kept_whole(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene the catalog never heard of
    let id = a_scene(1_000);

    // when: it is written whole
    rewritten(catalog, &an_entry(id, "The loom", "It hummed.", 3)).await;

    // then: it is listed as written
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "It hummed.")]
    );
}

pub async fn a_rewrite_mends_what_is_kept_at_the_same_version(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene kept with a title and an opening that went wrong, at version 3
    let id = a_scene(1_000);
    retitled(catalog, id, "Garbled", 3).await;
    opened(catalog, id, "Garbled too.", 3).await;

    // when: it is written whole at the same versions
    rewritten(catalog, &an_entry(id, "The loom", "It hummed.", 3)).await;

    // then: what went wrong is mended
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "It hummed.")]
    );
}

pub async fn a_rewrite_leaves_a_part_kept_at_a_newer_version(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene whose newer title was heard while the rebuild read an older one
    let id = a_scene(1_000);
    retitled(catalog, id, "The loom, again", 4).await;

    // when: it is written whole at an older version
    rewritten(catalog, &an_entry(id, "The loom", "It hummed.", 3)).await;

    // then: the newer title stands, and the opening is written
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom, again", "It hummed.")]
    );
    // and: a title heard later at the older version changes nothing
    retitled(catalog, id, "The loom", 3).await;
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom, again", "It hummed.")]
    );
}

pub async fn a_rewrite_of_a_scene_in_the_trash_keeps_it_out_of_the_list(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene listed
    let id = a_scene(1_000);
    rewritten(catalog, &an_entry(id, "The loom", "", 1)).await;

    // when: it is written whole as lying in the trash
    let mut entry = an_entry(id, "The loom", "", 2);
    entry.in_the_trash = true;
    rewritten(catalog, &entry).await;

    // then: it is not listed
    assert!(listed(catalog, "project_1").await.is_empty());
    // and: it is still kept, and counted
    assert_eq!(catalog.ids_after(None, 10).await.expect("ids"), vec![id]);
    assert_eq!(catalog.count().await.expect("a count"), 1);
}

pub async fn a_scene_gone_is_forgotten_and_tells_the_project_it_was_kept_under(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene kept
    let id = a_scene(1_000);
    rewritten(catalog, &an_entry(id, "The loom", "", 1)).await;

    // when: it is forgotten as gone
    let project = catalog
        .forget_gone(id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");

    // then: it tells the project it was kept under
    assert_eq!(project, Some(a_project("project_1")));
    // and: it is kept no longer
    assert!(catalog.ids_after(None, 10).await.expect("ids").is_empty());
    // and: a scene never kept tells none
    assert_eq!(
        catalog
            .forget_gone(a_scene(2_000), clock::at(5_000))
            .await
            .expect("forgetting should succeed"),
        None
    );
    // and: its tombstone keeps a later rewrite out
    rewritten(catalog, &an_entry(id, "The loom", "", 2)).await;
    assert!(listed(catalog, "project_1").await.is_empty());
}

pub async fn the_ids_kept_are_paged_through_in_order(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: three scenes of two projects
    let (first, second, third) = (a_scene(1_000), a_scene(2_000), a_scene(3_000));
    rewritten(catalog, &an_entry(third, "Third", "", 1)).await;
    rewritten(catalog, &an_entry(first, "First", "", 1)).await;
    let mut elsewhere = an_entry(second, "Second", "", 1);
    elsewhere.project = a_project("project_2");
    rewritten(catalog, &elsewhere).await;

    // when: the ids are asked for, two at a time
    let page = catalog.ids_after(None, 2).await.expect("ids");

    // then: they come in order, whatever project they are of
    assert_eq!(page, vec![first, second]);
    // and: the rest comes after the last of them
    assert_eq!(
        catalog.ids_after(Some(second), 2).await.expect("ids"),
        vec![third]
    );
    // and: all are counted
    assert_eq!(catalog.count().await.expect("a count"), 3);
}

pub async fn a_project_nobody_wrote_in_lists_nothing(catalog: &Committing<'_, impl SceneCatalog>) {
    // expect: a project nobody wrote in lists nothing
    assert!(listed(catalog, "project_1").await.is_empty());
}

pub async fn a_remembered_scene_is_listed_untitled_and_without_an_opening(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene
    let id = a_scene(1_000);

    // when: it is remembered
    remembered(catalog, id).await;

    // then: it is listed untitled and without an opening
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "", "")]
    );
}

pub async fn another_project_sees_none_of_them(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a scene remembered in one project
    remembered(catalog, a_scene(1_000)).await;

    // then: another project lists nothing
    assert!(listed(catalog, "project_2").await.is_empty());
}

pub async fn scenes_are_listed_in_order_a_page_at_a_time(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: three scenes remembered out of order
    let [first, second, third] = [a_scene(1_000), a_scene(2_000), a_scene(3_000)];
    for id in [third, first, second] {
        remembered(catalog, id).await;
    }

    // when: they are listed two at a time
    let page = catalog
        .in_project_after(&a_project("project_1"), None, 2)
        .await
        .expect("listing should succeed");
    let rest = catalog
        .in_project_after(&a_project("project_1"), Some(second), 2)
        .await
        .expect("listing should succeed");

    // then: the first page holds the first two in order
    assert_eq!(
        page.iter().map(|scene| scene.id).collect::<Vec<_>>(),
        vec![first, second]
    );
    // and: the next page holds the rest
    assert_eq!(
        rest.iter().map(|scene| scene.id).collect::<Vec<_>>(),
        vec![third],
        "the next page starts after the last scene of the one before"
    );
}

pub async fn a_retitle_names_the_scene(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a remembered scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;

    // when: it is retitled
    retitled(catalog, id, "The loom", 1).await;

    // then: it is listed under its title
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "")]
    );
}

pub async fn a_late_retitle_does_not_undo_a_newer_one(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a remembered scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;

    // when: a newer title arrives before an older one
    retitled(catalog, id, "The loom, again", 2).await;
    retitled(catalog, id, "The loom", 1).await;

    // then: the newer title stands
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom, again", "")],
        "the version tells which title came last, whatever order they arrive in"
    );
}

pub async fn an_opening_is_kept_beside_the_title(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a titled scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;
    retitled(catalog, id, "The loom", 1).await;

    // when: its opening is noted
    opened(catalog, id, "The loom stood silent.", 1).await;

    // then: it is listed with both
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "The loom stood silent.")]
    );
}

pub async fn a_late_opening_does_not_undo_a_newer_one(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a remembered scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;

    // when: a newer opening arrives before an older one
    opened(catalog, id, "Then it spoke.", 2).await;
    opened(catalog, id, "The loom stood silent.", 1).await;

    // then: the newer opening stands
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "", "Then it spoke.")]
    );
}

pub async fn a_scene_named_before_it_was_remembered_is_listed_and_keeps_its_name(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene
    let id = a_scene(1_000);

    // when: it is titled and opened before it is remembered
    retitled(catalog, id, "The loom", 1).await;
    opened(catalog, id, "The loom stood silent.", 1).await;
    remembered(catalog, id).await;

    // then: it is listed with its title and opening
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "The loom stood silent.")],
        "messages may come in any order, and the one saying a scene exists must not wipe its name"
    );
}

pub async fn the_summary_of_a_scene_is_what_is_kept(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: a scene retitled and opened out of order
    let id = a_scene(1_000);
    let forgotten_one = a_scene(2_000);
    remembered(catalog, id).await;
    retitled(catalog, id, "The loom, again", 2).await;
    retitled(catalog, id, "The loom", 1).await;
    opened(catalog, id, "Once there was", 5).await;
    opened(catalog, id, "Before that", 3).await;
    // and: a forgotten scene
    remembered(catalog, forgotten_one).await;
    forgotten(catalog, forgotten_one).await;

    // when: the summaries of it, the forgotten one and one never remembered are asked for
    let kept = catalog.summary_of(id).await.expect("asking should succeed");
    let gone = catalog
        .summary_of(forgotten_one)
        .await
        .expect("asking should succeed");
    let never = catalog
        .summary_of(a_scene(3_000))
        .await
        .expect("asking should succeed");

    // then: the scene's summary has its newest title and opening
    assert_eq!(
        kept,
        Some(a_summary(id, "The loom, again", "Once there was"))
    );
    // and: the others have none
    assert_eq!((gone, never), (None, None));
}

pub async fn a_forgotten_scene_is_not_listed(catalog: &Committing<'_, impl SceneCatalog>) {
    // given: two remembered scenes
    let [gone, kept] = [a_scene(1_000), a_scene(2_000)];
    remembered(catalog, gone).await;
    remembered(catalog, kept).await;

    // when: one is forgotten
    forgotten(catalog, gone).await;

    // then: only the other is listed
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(kept, "", "")]
    );
}

pub async fn nothing_arriving_after_a_scene_was_forgotten_brings_it_back(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a forgotten scene
    let id = a_scene(1_000);
    forgotten(catalog, id).await;

    // when: it is remembered, retitled and opened after
    remembered(catalog, id).await;
    retitled(catalog, id, "The loom", 7).await;
    opened(catalog, id, "The loom stood silent.", 9).await;

    // then: it is not listed
    assert!(
        listed(catalog, "project_1").await.is_empty(),
        "a scene named just before it was deleted can have its name arrive after the deletion"
    );
}

pub async fn forgetting_what_was_never_remembered_is_harmless(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene never remembered
    let id = a_scene(1_000);

    // when: it is forgotten twice
    forgotten(catalog, id).await;
    forgotten(catalog, id).await;

    // then: nothing is listed
    assert!(listed(catalog, "project_1").await.is_empty());
}

async fn begun(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
    project: &str,
    change: u64,
    total: u64,
) -> bool {
    tasks
        .begin(&a_project(project), change, total, None)
        .await
        .expect("beginning should succeed")
}

async fn standing(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
    project: &str,
) -> Option<QuotationRestylingStanding> {
    tasks
        .standing(&a_project(project))
        .await
        .expect("asking how a restyling stands should succeed")
}

async fn progressed(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
    change: u64,
    from: Option<&str>,
    to: Option<&str>,
    done: u64,
    finished: bool,
) -> bool {
    tasks
        .progressed(
            &a_project("project_1"),
            change,
            Page { from, to, done },
            finished,
        )
        .await
        .expect("counting progress should succeed")
}

async fn progress(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) -> Option<QuotationRestylingProgress> {
    tasks
        .progress(&a_project("project_1"))
        .await
        .expect("reading progress should succeed")
}

fn so_far(
    change: u64,
    total: u64,
    done: u64,
    finished: bool,
) -> Option<QuotationRestylingProgress> {
    Some(QuotationRestylingProgress {
        change,
        total,
        done,
        finished,
    })
}

fn standing_at(
    change: u64,
    cursor: Option<&str>,
    finished: bool,
) -> Option<QuotationRestylingStanding> {
    Some(QuotationRestylingStanding {
        change,
        cursor: cursor.map(str::to_owned),
        finished,
    })
}

pub async fn the_first_change_begins_the_book(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // then: the first change begins
    assert!(begun(tasks, "project_1", 3, 7).await);
    // and: stands at the start, unfinished
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(3, None, false)
    );
}

pub async fn a_newer_change_takes_the_book_from_an_older_one(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a begun change
    begun(tasks, "project_1", 3, 7).await;

    // then: a newer change begins
    assert!(begun(tasks, "project_1", 5, 7).await);
    // and: the older one cannot begin again
    assert!(
        !begun(tasks, "project_1", 3, 7).await,
        "the older change has lost the book for good"
    );
    // and: the newer one stands
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(5, None, false)
    );
}

pub async fn the_same_change_begun_again_keeps_how_far_it_got(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a change that got some way
    begun(tasks, "project_1", 5, 7).await;
    progressed(tasks, 5, None, Some("scene_3"), 3, false).await;

    // then: beginning it again begins nothing
    assert!(
        !begun(tasks, "project_1", 5, 7).await,
        "a first message heard again must not start the count over"
    );
    // and: its progress is kept
    assert_eq!(progress(tasks).await, so_far(5, 7, 3, false));
    // and: so is where it stands
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(5, Some("scene_3"), false)
    );
}

pub async fn another_book_is_begun_on_its_own(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a change begun in one book
    begun(tasks, "project_1", 5, 7).await;

    // then: an older change begins in another
    assert!(begun(tasks, "project_2", 3, 1).await);
}

pub async fn a_forgotten_task_keeps_no_progress_and_leaves_the_others(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: changes begun in two books
    begun(tasks, "project_1", 3, 7).await;
    begun(tasks, "project_2", 3, 1).await;

    // when: the first book's task is forgotten
    tasks
        .forget_task(&a_project("project_1"))
        .await
        .expect("forgetting should succeed");

    // then: it has no progress and stands nowhere
    assert_eq!(progress(tasks).await, None);
    assert_eq!(standing(tasks, "project_1").await, None);
    // and: the other book's task stays
    assert_eq!(
        standing(tasks, "project_2").await,
        standing_at(3, None, false)
    );
    // and: forgetting it again does not fail
    tasks
        .forget_task(&a_project("project_1"))
        .await
        .expect("forgetting again should succeed");
}

pub async fn a_book_never_restyled_has_no_progress(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // then: a book never restyled has no progress
    assert_eq!(progress(tasks).await, None);
    // and: stands nowhere
    assert_eq!(standing(tasks, "project_1").await, None);
}

pub async fn a_restyling_counts_its_pages_until_it_is_finished(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a begun change
    assert!(begun(tasks, "project_1", 5, 7).await);

    // when: a first page is counted
    assert!(progressed(tasks, 5, None, Some("scene_4"), 4, false).await);
    // then: its scenes are done
    assert_eq!(progress(tasks).await, so_far(5, 7, 4, false));

    // when: the last page is counted
    assert!(progressed(tasks, 5, Some("scene_4"), Some("scene_7"), 3, true).await);
    // then: every scene is done and the restyling finished
    assert_eq!(progress(tasks).await, so_far(5, 7, 7, true));
    // and: it stands at the last scene
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(5, Some("scene_7"), true)
    );
}

pub async fn a_page_counted_twice_is_counted_once(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a change with a page counted
    begun(tasks, "project_1", 5, 7).await;
    progressed(tasks, 5, None, Some("scene_4"), 4, false).await;

    // then: the same page is not counted again
    assert!(
        !progressed(tasks, 5, None, Some("scene_4"), 4, false).await,
        "the page was counted when the cursor stood where it began"
    );
    // and: the progress is as it was
    assert_eq!(progress(tasks).await, so_far(5, 7, 4, false));
}

pub async fn a_finished_restyling_counts_no_more(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a finished restyling
    begun(tasks, "project_1", 5, 1).await;
    progressed(tasks, 5, None, None, 0, true).await;

    // then: no more pages are counted
    assert!(!progressed(tasks, 5, None, None, 0, true).await);
    // and: the progress is as it was
    assert_eq!(progress(tasks).await, so_far(5, 1, 0, true));
}

pub async fn a_newer_change_begins_counting_afresh(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a finished restyling
    begun(tasks, "project_1", 5, 7).await;
    progressed(tasks, 5, None, Some("scene_7"), 7, true).await;

    // when: a newer change begins
    assert!(begun(tasks, "project_1", 6, 2).await);

    // then: its progress starts at nothing
    assert_eq!(progress(tasks).await, so_far(6, 2, 0, false));
    // and: it stands at the start
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(6, None, false)
    );
}

pub async fn an_older_change_neither_begins_nor_counts(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a begun change
    begun(tasks, "project_1", 5, 7).await;

    // then: an older change does not begin
    assert!(!begun(tasks, "project_1", 3, 9).await);
    // and: its pages are not counted
    assert!(!progressed(tasks, 3, None, Some("scene_2"), 2, true).await);

    // and: the progress is the newer change's
    assert_eq!(
        progress(tasks).await,
        so_far(5, 7, 0, false),
        "the bar shows the newest change, not what is left of an older one"
    );
}

pub async fn a_continuation_nobody_began_counts_from_its_cursor(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // when: a change begins from a cursor nobody began
    assert!(
        tasks
            .begin(&a_project("project_1"), 5, 0, Some("scene_3"))
            .await
            .expect("beginning should succeed")
    );

    // then: its progress starts at nothing
    assert_eq!(progress(tasks).await, so_far(5, 0, 0, false));
    // and: it stands at its cursor
    assert_eq!(
        standing(tasks, "project_1").await,
        standing_at(5, Some("scene_3"), false)
    );
}

pub async fn a_forgotten_tombstone_keeps_nothing_out_and_a_later_one_still_does(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene forgotten long ago
    let long_gone = a_scene(1_000);
    let just_gone = a_scene(1_001);
    forgotten_at(catalog, long_gone, 1_000).await;
    // and: one forgotten at the moment asked about
    forgotten_at(catalog, just_gone, 2_000).await;

    // when: the tombstones laid before that moment are forgotten
    assert_eq!(forget_long_gone(catalog, 2_000, u64::MAX).await, 1);
    // and: both scenes are opened after
    for scene in [long_gone, just_gone] {
        opened(catalog, scene, "It was late.", 3).await;
    }

    // then: only the one long gone is listed again
    assert_eq!(
        listed(catalog, "project_1")
            .await
            .iter()
            .map(|summary| summary.id)
            .collect::<Vec<_>>(),
        vec![long_gone],
        "laid at the moment asked about is not before it"
    );
}

pub async fn the_tombstone_of_a_scene_is_laid_once_when_it_first_went(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene forgotten long ago
    let scene = a_scene(1_000);
    forgotten_at(catalog, scene, 1_000).await;
    // and: forgotten again lately
    forgotten_at(catalog, scene, 5_000).await;

    // then: its tombstone counts as laid long ago
    assert_eq!(
        forget_long_gone(catalog, 2_000, u64::MAX).await,
        1,
        "a deletion heard again is the same deletion"
    );
}

pub async fn tombstones_are_forgotten_oldest_first_and_at_most_so_many(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: three scenes forgotten at different moments
    let newest = a_scene(1_000);
    let oldest = a_scene(1_001);
    let older = a_scene(1_002);
    for (scene, seconds) in [(newest, 1_002), (oldest, 1_000), (older, 1_001)] {
        forgotten_at(catalog, scene, seconds).await;
    }

    // when: at most two tombstones are forgotten
    assert_eq!(forget_long_gone(catalog, 9_000, 2).await, 2);
    // and: all three scenes are opened after
    for scene in [newest, oldest, older] {
        opened(catalog, scene, "It was late.", 9).await;
    }

    // then: the two oldest are listed again
    let mut listed_now: Vec<SceneId> = listed(catalog, "project_1")
        .await
        .iter()
        .map(|summary| summary.id)
        .collect();
    listed_now.sort();
    let mut forgotten_first = vec![oldest, older];
    forgotten_first.sort();
    assert_eq!(listed_now, forgotten_first);
    // and: one tombstone is left to forget
    assert_eq!(forget_long_gone(catalog, 9_000, 2).await, 1);
}

pub async fn what_was_catalogued_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a remembered scene
    let kept = a_scene(1_000);
    catalog
        .remember(kept, &a_project("project_1"))
        .await
        .expect("remembering should succeed");
    // and: a transaction that remembers, retitles and forgets scenes
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .remember(&mut transaction, a_scene(2_000), &a_project("project_1"))
        .await
        .expect("remembering should succeed");
    uncommitted
        .retitle(
            &mut transaction,
            kept,
            &a_project("project_1"),
            &SceneTitle::new("Never titled").expect("a plain title"),
            1,
        )
        .await
        .expect("retitling should succeed");
    uncommitted
        .forget(
            &mut transaction,
            kept,
            &a_project("project_1"),
            clock::at(3_000),
        )
        .await
        .expect("forgetting should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the scene is listed as it was
    let listed = catalog
        .in_project_after(&a_project("project_1"), None, 10)
        .await
        .expect("listing should succeed");
    assert_eq!(
        listed.iter().map(|summary| summary.id).collect::<Vec<_>>(),
        vec![kept]
    );
    assert_eq!(listed[0].title, SceneTitle::untitled());
}

pub async fn a_claim_made_in_a_transaction_that_is_dropped_was_never_made(
    tasks: &Committing<'_, impl QuotationRestylingTasks>,
) {
    // given: a transaction that begins a change
    let mut transaction = tasks.begun().await;
    tasks
        .uncommitted()
        .begin(&mut transaction, &a_project("project_1"), 5, 10, None)
        .await
        .expect("beginning should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the book has no progress
    assert_eq!(
        tasks
            .progress(&a_project("project_1"))
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn a_scene_in_the_trash_is_neither_listed_nor_summed_up(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: two named scenes
    let kept = a_scene(1_000);
    let thrown = a_scene(2_000);
    remembered(catalog, kept).await;
    retitled(catalog, kept, "The loom", 1).await;
    remembered(catalog, thrown).await;
    retitled(catalog, thrown, "The weft", 1).await;

    // when: one goes into the trash
    trashed(catalog, thrown, 2).await;

    // then: only the other is listed
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(kept, "The loom", "")]
    );
    // and: the one in the trash has no summary
    assert_eq!(
        catalog
            .summary_of(thrown)
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn a_restored_scene_is_listed_again_as_it_was(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a named scene in the trash
    let id = a_scene(1_000);
    remembered(catalog, id).await;
    retitled(catalog, id, "The loom", 1).await;
    opened(catalog, id, "Once there was", 1).await;
    trashed(catalog, id, 2).await;

    // when: it is restored
    restored(catalog, id, 3).await;

    // then: it is listed with its title and opening
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "The loom", "Once there was")]
    );
    assert_eq!(
        catalog.summary_of(id).await.expect("asking should succeed"),
        Some(a_summary(id, "The loom", "Once there was"))
    );
}

pub async fn a_late_trashing_does_not_undo_a_newer_restoring(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a remembered scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;

    // when: its restoring arrives before its trashing
    restored(catalog, id, 3).await;
    trashed(catalog, id, 2).await;

    // then: it is listed
    assert_eq!(
        listed(catalog, "project_1").await,
        vec![a_summary(id, "", "")],
        "the version tells which came last, whatever order they arrive in"
    );
}

pub async fn a_scene_trashed_before_it_was_remembered_stays_out_of_the_list(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a scene trashed before its creation arrived
    let id = a_scene(1_000);
    trashed(catalog, id, 2).await;

    // when: its creation arrives
    remembered(catalog, id).await;

    // then: it is not listed
    assert!(listed(catalog, "project_1").await.is_empty());
}

pub async fn nothing_trashed_after_a_scene_was_forgotten_brings_it_back(
    catalog: &Committing<'_, impl SceneCatalog>,
) {
    // given: a forgotten scene
    let id = a_scene(1_000);
    remembered(catalog, id).await;
    forgotten(catalog, id).await;

    // when: a late restoring arrives
    restored(catalog, id, 3).await;

    // then: it is not listed
    assert!(listed(catalog, "project_1").await.is_empty());
}

macro_rules! restyling_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing_tasks()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing_catalog()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::suite::conformance_case!(
            $workbench,
            what_was_catalogued_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::suite::restyling_case!(
            $workbench,
            a_claim_made_in_a_transaction_that_is_dropped_was_never_made
        );
        $crate::suite::conformance_case!($workbench, a_project_nobody_wrote_in_lists_nothing);
        $crate::suite::conformance_case!($workbench, a_rewrite_writes_a_scene_never_kept_whole);
        $crate::suite::conformance_case!(
            $workbench,
            a_rewrite_mends_what_is_kept_at_the_same_version
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_rewrite_leaves_a_part_kept_at_a_newer_version
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_rewrite_of_a_scene_in_the_trash_keeps_it_out_of_the_list
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_gone_is_forgotten_and_tells_the_project_it_was_kept_under
        );
        $crate::suite::conformance_case!($workbench, the_ids_kept_are_paged_through_in_order);
        $crate::suite::conformance_case!(
            $workbench,
            a_remembered_scene_is_listed_untitled_and_without_an_opening
        );
        $crate::suite::conformance_case!($workbench, another_project_sees_none_of_them);
        $crate::suite::conformance_case!($workbench, scenes_are_listed_in_order_a_page_at_a_time);
        $crate::suite::conformance_case!($workbench, a_retitle_names_the_scene);
        $crate::suite::conformance_case!($workbench, a_late_retitle_does_not_undo_a_newer_one);
        $crate::suite::conformance_case!($workbench, an_opening_is_kept_beside_the_title);
        $crate::suite::conformance_case!($workbench, a_late_opening_does_not_undo_a_newer_one);
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_named_before_it_was_remembered_is_listed_and_keeps_its_name
        );
        $crate::suite::conformance_case!($workbench, the_summary_of_a_scene_is_what_is_kept);
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_in_the_trash_is_neither_listed_nor_summed_up
        );
        $crate::suite::conformance_case!($workbench, a_restored_scene_is_listed_again_as_it_was);
        $crate::suite::conformance_case!(
            $workbench,
            a_late_trashing_does_not_undo_a_newer_restoring
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_trashed_before_it_was_remembered_stays_out_of_the_list
        );
        $crate::suite::conformance_case!(
            $workbench,
            nothing_trashed_after_a_scene_was_forgotten_brings_it_back
        );
        $crate::suite::conformance_case!($workbench, a_forgotten_scene_is_not_listed);
        $crate::suite::conformance_case!(
            $workbench,
            nothing_arriving_after_a_scene_was_forgotten_brings_it_back
        );
        $crate::suite::conformance_case!(
            $workbench,
            forgetting_what_was_never_remembered_is_harmless
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_forgotten_tombstone_keeps_nothing_out_and_a_later_one_still_does
        );
        $crate::suite::conformance_case!(
            $workbench,
            the_tombstone_of_a_scene_is_laid_once_when_it_first_went
        );
        $crate::suite::conformance_case!(
            $workbench,
            tombstones_are_forgotten_oldest_first_and_at_most_so_many
        );
        $crate::suite::restyling_case!($workbench, the_first_change_begins_the_book);
        $crate::suite::restyling_case!($workbench, a_newer_change_takes_the_book_from_an_older_one);
        $crate::suite::restyling_case!(
            $workbench,
            the_same_change_begun_again_keeps_how_far_it_got
        );
        $crate::suite::restyling_case!($workbench, another_book_is_begun_on_its_own);
        $crate::suite::restyling_case!($workbench, a_book_never_restyled_has_no_progress);
        $crate::suite::restyling_case!(
            $workbench,
            a_forgotten_task_keeps_no_progress_and_leaves_the_others
        );
        $crate::suite::restyling_case!(
            $workbench,
            a_restyling_counts_its_pages_until_it_is_finished
        );
        $crate::suite::restyling_case!($workbench, a_page_counted_twice_is_counted_once);
        $crate::suite::restyling_case!($workbench, a_finished_restyling_counts_no_more);
        $crate::suite::restyling_case!($workbench, a_newer_change_begins_counting_afresh);
        $crate::suite::restyling_case!($workbench, an_older_change_neither_begins_nor_counts);
        $crate::suite::restyling_case!(
            $workbench,
            a_continuation_nobody_began_counts_from_its_cursor
        );
    };
}

pub(crate) use {conformance_case, conformance_tests, restyling_case};
