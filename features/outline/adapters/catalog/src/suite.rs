use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};

use outline_core::{
    Attachment, CatalogError, OutlineCatalog, OutlineId, OutlineSummary, ProjectLink,
};
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions, Tried};

static INDEXED: AtomicU64 = AtomicU64::new(1);

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: OutlineCatalog;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn tombstones(&self) -> &dyn Tombstones;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            catalog: self.store(),
            transactions: self.transactions(),
            tombstones: self.tombstones(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    transactions: &'a dyn Transactions,
    tombstones: &'a dyn Tombstones,
}

impl<C: OutlineCatalog> Committing<'_, C> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub fn uncommitted(&self) -> &C {
        self.catalog
    }

    pub fn tombstones(&self) -> &dyn Tombstones {
        self.tombstones
    }

    pub async fn remember(&self, summary: &OutlineSummary) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget(
        &self,
        outline: &OutlineId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, outline, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn holds(
        &self,
        outline: OutlineId,
        attachments: &[Attachment],
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .holds(
                    transaction,
                    outline,
                    INDEXED.fetch_add(1, Ordering::Relaxed),
                    attachments,
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn outlines_holding(
        &self,
        attachment: &Attachment,
    ) -> Result<Vec<OutlineId>, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .outlines_holding(transaction, attachment)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn removed_since(
        &self,
        outline: OutlineId,
        since: Option<OffsetDateTime>,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .removed_since(transaction, outline, since)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn held_though_tombstoned(
        &self,
        outline: OutlineId,
    ) -> Result<Vec<Attachment>, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .held_though_tombstoned(transaction, outline)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn lay_tombstone(
        &self,
        attachment: &Attachment,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .lay_tombstone(transaction, attachment, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let done = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

impl<C> Deref for Committing<'_, C> {
    type Target = C;

    fn deref(&self) -> &C {
        self.catalog
    }
}

pub fn a_summary(id: OutlineId, project: &str) -> OutlineSummary {
    OutlineSummary {
        id,
        project: ProjectLink::from(project),
    }
}

pub async fn a_remembered_outline_is_listed_in_its_project(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline of a project
    let summary = a_summary(OutlineId::generate(clock::at(1_000)), "project_1");

    // when: it is remembered
    catalog
        .remember(&summary)
        .await
        .expect("remembering should succeed");

    // and: the project's outlines are listed
    let found = catalog
        .in_project(&ProjectLink::from("project_1"))
        .await
        .expect("listing should succeed");

    // then: it is listed
    assert_eq!(found, vec![summary]);
}

pub async fn a_project_that_never_opened_an_outline_lists_nothing(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // when: a project that never opened an outline is listed
    let found = catalog
        .in_project(&ProjectLink::from("project_empty"))
        .await
        .expect("listing an unknown project should not fail");

    // then: nothing is listed
    assert!(
        found.is_empty(),
        "an empty listing is what tells the service to start one"
    );
}

pub async fn outlines_of_other_projects_are_not_listed(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline of one project remembered
    catalog
        .remember(&a_summary(
            OutlineId::generate(clock::at(1_000)),
            "project_mine",
        ))
        .await
        .expect("remembering should succeed");

    // when: another project is listed
    let found = catalog
        .in_project(&ProjectLink::from("project_theirs"))
        .await
        .expect("listing should succeed");

    // then: nothing is listed
    assert!(found.is_empty());
}

pub async fn remembering_the_same_outline_again_replaces_what_was_there(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline remembered
    let id = OutlineId::generate(clock::at(1_000));
    catalog
        .remember(&a_summary(id, "project_1"))
        .await
        .expect("remembering should succeed");

    // when: it is remembered again
    catalog
        .remember(&a_summary(id, "project_1"))
        .await
        .expect("remembering again should succeed");

    // and: its project is listed
    let found = catalog
        .in_project(&ProjectLink::from("project_1"))
        .await
        .expect("listing should succeed");

    // then: it is listed once
    assert_eq!(
        found.len(),
        1,
        "a projection is keyed by the outline, so a second write replaces rather than accrues"
    );
}

pub async fn a_project_lists_its_outlines_in_a_settled_order(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: outlines of one project remembered latest first
    let opened: Vec<OutlineId> = (1..=6)
        .map(|nth| OutlineId::generate(clock::at(nth * 1_000)))
        .collect();

    for id in opened.iter().rev() {
        catalog
            .remember(&a_summary(*id, "project_1"))
            .await
            .expect("remembering should succeed");
    }

    // when: the project is listed
    let found = catalog
        .in_project(&ProjectLink::from("project_1"))
        .await
        .expect("listing should succeed");

    // then: they are listed earliest first
    assert_eq!(
        found
            .into_iter()
            .map(|outline| outline.id)
            .collect::<Vec<_>>(),
        opened,
        "one outline ships, but find-or-start must not pick a different one each time"
    );
}

async fn indexed_as_of(
    catalog: &Committing<'_, impl OutlineCatalog>,
    outline: OutlineId,
    version: u64,
    attachments: &[Attachment],
) {
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .holds(&mut transaction, outline, version, attachments)
        .await
        .expect("indexing should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
}

pub async fn an_older_index_heard_after_a_newer_one_changes_nothing(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    indexed_as_of(catalog, outline, 5, &[Attachment::scene("scene_5")]).await;

    // when: an older version holding another scene is heard
    indexed_as_of(catalog, outline, 4, &[Attachment::scene("scene_4")]).await;

    // then: it is still found by the scene it held
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_5"))
            .await
            .expect("looking should succeed"),
        vec![outline],
        "what an older read held is not what the outline holds now"
    );
    // and: not by what the older version held
    assert!(
        catalog
            .outlines_holding(&Attachment::scene("scene_4"))
            .await
            .expect("looking should succeed")
            .is_empty()
    );
    // when: a newer version is heard
    indexed_as_of(catalog, outline, 6, &[Attachment::scene("scene_6")]).await;
    // then: it is no longer found by the scene it held
    assert!(
        catalog
            .outlines_holding(&Attachment::scene("scene_5"))
            .await
            .expect("looking should succeed")
            .is_empty(),
        "a newer one replaces it"
    );
}

pub async fn an_index_at_the_version_kept_writes_it_again(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    indexed_as_of(catalog, outline, 5, &[Attachment::scene("scene_5")]).await;

    // when: it is indexed again at the same version, as a rebuild writing it anew does
    indexed_as_of(catalog, outline, 5, &[Attachment::scene("scene_6")]).await;

    // then: it is found by what was written again
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_6"))
            .await
            .expect("looking should succeed"),
        vec![outline],
        "a rebuild mends what is kept at the same version"
    );
    // and: no longer by what was there before
    assert!(
        catalog
            .outlines_holding(&Attachment::scene("scene_5"))
            .await
            .expect("looking should succeed")
            .is_empty()
    );
}

pub async fn every_outline_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: two outlines of two projects, one holding a scene
    let ids: Vec<OutlineId> = [3_000, 1_000, 2_000]
        .into_iter()
        .map(|at| OutlineId::generate(clock::at(at)))
        .collect();
    catalog
        .remember(&a_summary(ids[0], "project_1"))
        .await
        .expect("remembering should succeed");
    catalog
        .remember(&a_summary(ids[1], "project_2"))
        .await
        .expect("remembering should succeed");
    indexed_as_of(catalog, ids[1], 2, &[Attachment::scene("scene_1")]).await;
    // and: an outline kept only by the version it was indexed at
    indexed_as_of(catalog, ids[2], 3, &[]).await;
    let mut in_order = ids.clone();
    in_order.sort_by_key(OutlineId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(catalog.count().await.expect("counting should succeed"), 3);
}

pub async fn an_outline_whose_index_version_is_forgotten_takes_any_version_again(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    indexed_as_of(catalog, outline, 5, &[Attachment::scene("scene_5")]).await;

    // when: the version it was indexed at is forgotten
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .forget_index_version(&mut transaction, outline)
        .await
        .expect("forgetting should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");
    // and: an older version is heard
    indexed_as_of(catalog, outline, 1, &[Attachment::scene("scene_1")]).await;

    // then: it is found by what the older version held
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed"),
        vec![outline],
        "nothing is left of the version it was indexed at"
    );
}

pub async fn a_scene_nobody_placed_is_in_no_outline(catalog: &Committing<'_, impl OutlineCatalog>) {
    // when: outlines holding a scene nobody placed are looked for
    let found = catalog
        .outlines_holding(&Attachment::scene("scene_loose"))
        .await
        .expect("looking should succeed");

    // then: none is found
    assert!(
        found.is_empty(),
        "a scene in the pool and not in the work is not an error, it is simply not in the work yet"
    );
}

pub async fn an_attached_scene_names_the_outline_holding_it(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline
    let outline = OutlineId::generate(clock::at(1_000));

    // when: it is indexed as holding a scene
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // then: it is found by the scene
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed"),
        vec![outline]
    );
}

pub async fn everything_in_an_outline_names_it(catalog: &Committing<'_, impl OutlineCatalog>) {
    // given: an outline and the scenes and idea it holds
    let outline = OutlineId::generate(clock::at(1_000));
    let held = [
        Attachment::scene("scene_1"),
        Attachment::scene("scene_2"),
        Attachment::idea("idea_1"),
    ];

    // when: it is indexed as holding them
    catalog
        .holds(outline, &held)
        .await
        .expect("indexing should succeed");

    // then: it is found by each of them
    for attachment in &held {
        assert_eq!(
            catalog
                .outlines_holding(attachment)
                .await
                .expect("looking should succeed"),
            vec![outline],
            "an outline holds everything it was given, not only the first"
        );
    }
}

pub async fn a_scene_may_sit_in_more_than_one_outline(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: two outlines
    let earliest = OutlineId::generate(clock::at(1_000));
    let latest = OutlineId::generate(clock::at(2_000));
    // when: each is indexed as holding the same scene
    for outline in [latest, earliest] {
        catalog
            .holds(outline, &[Attachment::scene("scene_1")])
            .await
            .expect("indexing should succeed");
    }

    // then: both are found by the scene, earliest first
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed"),
        vec![earliest, latest],
        "one scene sits in at most one section, but the model allows a project several outlines"
    );
}

pub async fn what_an_outline_holds_is_replaced_not_added_to(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // when: it is indexed as holding another scene instead
    catalog
        .holds(outline, &[Attachment::scene("scene_2")])
        .await
        .expect("indexing again should succeed");

    // then: it is no longer found by the first
    assert!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed")
            .is_empty(),
        "the projector writes the whole set, so a detached scene falls out of the index"
    );
    // and: it is found by the second
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_2"))
            .await
            .expect("looking should succeed"),
        vec![outline]
    );
}

pub async fn what_stays_is_kept_what_left_is_dropped_and_what_came_is_added(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding two scenes and an idea
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(
            outline,
            &[
                Attachment::scene("scene_1"),
                Attachment::scene("scene_2"),
                Attachment::idea("idea_1"),
            ],
        )
        .await
        .expect("indexing should succeed");

    // when: it is indexed as holding one scene less and one scene more
    catalog
        .holds(
            outline,
            &[
                Attachment::scene("scene_2"),
                Attachment::idea("idea_1"),
                Attachment::scene("scene_3"),
            ],
        )
        .await
        .expect("indexing again should succeed");

    // then: it is not found by the scene it let go
    let holding = |attachment: Attachment| async move {
        catalog
            .outlines_holding(&attachment)
            .await
            .expect("looking should succeed")
    };
    assert!(holding(Attachment::scene("scene_1")).await.is_empty());
    // and: it is still found by what it kept
    assert_eq!(
        holding(Attachment::scene("scene_2")).await,
        vec![outline],
        "only what changed is written, so what stays must not be lost on the way"
    );
    assert_eq!(holding(Attachment::idea("idea_1")).await, vec![outline]);
    // and: it is found by the scene it took
    assert_eq!(holding(Attachment::scene("scene_3")).await, vec![outline]);
}

pub async fn one_outline_letting_a_scene_go_leaves_the_others_holding_it(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: two outlines indexed as holding the same scene
    let keeping = OutlineId::generate(clock::at(1_000));
    let dropping = OutlineId::generate(clock::at(2_000));
    for outline in [keeping, dropping] {
        catalog
            .holds(outline, &[Attachment::scene("scene_1")])
            .await
            .expect("indexing should succeed");
    }

    // when: one of them is indexed as holding nothing
    catalog
        .holds(dropping, &[])
        .await
        .expect("indexing should succeed");

    // then: only the other is found by the scene
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed"),
        vec![keeping],
        "an index kept in both directions must not forget the outlines that still hold it"
    );
}

pub async fn outlines_that_removed_a_section_long_ago_are_found_those_removed_first_first(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: three outlines, each remembering a section removed at another time
    let late = OutlineId::generate(clock::at(1_000));
    let early = OutlineId::generate(clock::at(2_000));
    let recent = OutlineId::generate(clock::at(3_000));
    for (outline, since) in [(late, 200), (early, 100), (recent, 900)] {
        catalog
            .removed_since(outline, Some(clock::at(since)))
            .await
            .expect("keeping should succeed");
    }

    // when: those that removed one by a time between are asked for
    let found = catalog
        .uncommitted()
        .removed_by(clock::at(500), 10)
        .await
        .expect("asking should succeed");

    // then: the two that removed one by then come, the one that did first coming first
    assert_eq!(found, vec![early, late]);
    // and: no more come than asked for
    assert_eq!(
        catalog
            .uncommitted()
            .removed_by(clock::at(500), 1)
            .await
            .expect("asking should succeed"),
        vec![early]
    );
    // and: one that removed a section right at that time is found
    assert_eq!(
        catalog
            .uncommitted()
            .removed_by(clock::at(100), 10)
            .await
            .expect("asking should succeed"),
        vec![early]
    );
    // and: none is found by a time before
    assert_eq!(
        catalog
            .uncommitted()
            .removed_by(clock::at(99), 10)
            .await
            .expect("asking should succeed"),
        Vec::<OutlineId>::new()
    );
}

pub async fn an_outline_that_remembers_no_removed_section_is_not_found_and_not_kept(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline that remembers a section removed long ago
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .removed_since(outline, Some(clock::at(100)))
        .await
        .expect("keeping should succeed");

    // when: it remembers none any more
    catalog
        .removed_since(outline, None)
        .await
        .expect("keeping should succeed");

    // then: it is not found
    assert!(
        catalog
            .uncommitted()
            .removed_by(clock::at(500), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: nothing of it is kept
    assert_eq!(
        catalog
            .uncommitted()
            .count()
            .await
            .expect("counting should succeed"),
        0
    );
}

pub async fn a_forgotten_outline_takes_its_removals_with_it(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline that remembers a section removed long ago
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .remember(&a_summary(outline, "project_1"))
        .await
        .expect("remembering should succeed");
    catalog
        .removed_since(outline, Some(clock::at(100)))
        .await
        .expect("keeping should succeed");

    // when: it is forgotten
    catalog
        .forget(&outline, clock::at(5_000))
        .await
        .expect("forgetting should succeed");

    // then: it is not found as removing anything
    assert!(
        catalog
            .uncommitted()
            .removed_by(clock::at(500), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: nothing of it is kept
    assert_eq!(
        catalog
            .uncommitted()
            .count()
            .await
            .expect("counting should succeed"),
        0
    );
}

pub async fn a_forgotten_outline_takes_its_scenes_with_it(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: two outlines of two projects, each indexed as holding the same scene
    let outline = OutlineId::generate(clock::at(1_000));
    let elsewhere = OutlineId::generate(clock::at(2_000));
    catalog
        .remember(&a_summary(outline, "project_1"))
        .await
        .expect("remembering should succeed");
    catalog
        .remember(&a_summary(elsewhere, "project_2"))
        .await
        .expect("remembering should succeed");
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");
    catalog
        .holds(elsewhere, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // when: one of them is forgotten
    catalog
        .forget(&outline, clock::at(5_000))
        .await
        .expect("forgetting should succeed");

    // then: its project lists nothing
    assert!(
        catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .is_empty()
    );
    // and: only the other is found by the scene
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("looking should succeed"),
        vec![elsewhere],
        "a forgotten outline must take its scenes with it, or the index keeps answering for an \
         outline that is gone — and leave every other outline's alone"
    );
}

pub async fn forgetting_an_outline_nobody_opened_is_harmless(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // expect: forgetting an outline nobody opened succeeds
    catalog
        .forget(&OutlineId::generate(clock::at(1_000)), clock::at(5_000))
        .await
        .expect("forgetting an unknown outline should not fail");
}

async fn held_though_tombstoned_by(
    catalog: &Committing<'_, impl OutlineCatalog>,
    outline: OutlineId,
) -> Vec<Attachment> {
    catalog
        .held_though_tombstoned(outline)
        .await
        .expect("looking for what is gone should succeed")
}

async fn tombstoned(catalog: &Committing<'_, impl OutlineCatalog>, attachment: Attachment) {
    tombstoned_at(catalog, attachment, 1_000).await;
}

async fn tombstoned_at(
    catalog: &Committing<'_, impl OutlineCatalog>,
    attachment: Attachment,
    seconds: i64,
) {
    catalog
        .lay_tombstone(&attachment, clock::at(seconds))
        .await
        .expect("laying a tombstone should succeed");
}

pub async fn nothing_held_is_gone_until_marked(catalog: &Committing<'_, impl OutlineCatalog>) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // then: nothing it holds is gone
    assert!(held_though_tombstoned_by(catalog, outline).await.is_empty());
}

pub async fn a_held_scene_marked_gone_is_named(catalog: &Committing<'_, impl OutlineCatalog>) {
    // given: an outline indexed as holding two scenes
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(
            outline,
            &[Attachment::scene("scene_1"), Attachment::scene("scene_2")],
        )
        .await
        .expect("indexing should succeed");

    // when: one of them is marked gone
    tombstoned(catalog, Attachment::scene("scene_1")).await;

    // then: that one is named as held though gone
    assert_eq!(
        held_though_tombstoned_by(catalog, outline).await,
        vec![Attachment::scene("scene_1")]
    );
}

pub async fn a_scene_marked_gone_before_it_was_held_is_named(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: a scene marked gone
    let outline = OutlineId::generate(clock::at(1_000));
    tombstoned(catalog, Attachment::scene("scene_1")).await;

    // when: an outline is indexed as holding it
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // then: it is named as held though gone
    assert_eq!(
        held_though_tombstoned_by(catalog, outline).await,
        vec![Attachment::scene("scene_1")],
        "the deletion may be heard before the attachment is indexed"
    );
}

pub async fn a_gone_scene_let_go_is_no_longer_named(catalog: &Committing<'_, impl OutlineCatalog>) {
    // given: an outline holding a scene marked gone
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");
    tombstoned(catalog, Attachment::scene("scene_1")).await;

    // when: it is indexed as holding nothing
    catalog
        .holds(outline, &[])
        .await
        .expect("indexing should succeed");

    // then: nothing it holds is gone
    assert!(held_though_tombstoned_by(catalog, outline).await.is_empty());
}

pub async fn marking_the_same_scene_gone_twice_is_harmless(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(outline, &[Attachment::scene("scene_1")])
        .await
        .expect("indexing should succeed");

    // when: the scene is marked gone twice
    tombstoned(catalog, Attachment::scene("scene_1")).await;
    tombstoned(catalog, Attachment::scene("scene_1")).await;

    // then: it is named as held though gone once
    assert_eq!(
        held_though_tombstoned_by(catalog, outline).await,
        vec![Attachment::scene("scene_1")]
    );
}

pub async fn a_gone_idea_is_not_mistaken_for_a_scene_of_the_same_id(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline indexed as holding a scene
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(outline, &[Attachment::scene("shared_1")])
        .await
        .expect("indexing should succeed");

    // when: an idea of the same id is marked gone
    tombstoned(catalog, Attachment::idea("shared_1")).await;

    // then: nothing it holds is gone
    assert!(held_though_tombstoned_by(catalog, outline).await.is_empty());
}

async fn forget_long_gone(
    catalog: &Committing<'_, impl OutlineCatalog>,
    before_seconds: i64,
    at_most: u64,
) -> u64 {
    catalog
        .forget_tombstones_laid_before(clock::at(before_seconds), at_most)
        .await
        .expect("forgetting tombstones should succeed")
}

pub async fn a_forgotten_tombstone_names_nothing_and_a_later_one_still_does(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline holding a scene marked gone long ago and an idea marked gone later
    let outline = OutlineId::generate(clock::at(1_000));
    catalog
        .holds(
            outline,
            &[
                Attachment::scene("scene_long_gone"),
                Attachment::idea("idea_just_gone"),
            ],
        )
        .await
        .expect("indexing should succeed");
    tombstoned_at(catalog, Attachment::scene("scene_long_gone"), 1_000).await;
    tombstoned_at(catalog, Attachment::idea("idea_just_gone"), 2_000).await;

    // when: tombstones laid before the later one are forgotten
    assert_eq!(forget_long_gone(catalog, 2_000, u64::MAX).await, 1);

    // then: only the idea is named as held though gone
    assert_eq!(
        held_though_tombstoned_by(catalog, outline).await,
        vec![Attachment::idea("idea_just_gone")],
        "laid at the moment asked about is not before it"
    );
}

pub async fn a_tombstone_is_laid_once_when_what_it_marks_first_went(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: a scene marked gone, and marked gone again later
    tombstoned_at(catalog, Attachment::scene("scene_1"), 1_000).await;
    tombstoned_at(catalog, Attachment::scene("scene_1"), 5_000).await;

    // then: forgetting tombstones laid between the two forgets it
    assert_eq!(
        forget_long_gone(catalog, 2_000, u64::MAX).await,
        1,
        "a deletion heard again is the same deletion"
    );
}

pub async fn tombstones_are_forgotten_oldest_first_and_at_most_so_many(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline holding three things marked gone at different moments
    let outline = OutlineId::generate(clock::at(1_000));
    let newest = Attachment::scene("scene_newest");
    catalog
        .holds(
            outline,
            &[
                newest.clone(),
                Attachment::scene("scene_oldest"),
                Attachment::idea("idea_older"),
            ],
        )
        .await
        .expect("indexing should succeed");
    for (gone, seconds) in [
        (newest.clone(), 1_002),
        (Attachment::scene("scene_oldest"), 1_000),
        (Attachment::idea("idea_older"), 1_001),
    ] {
        tombstoned_at(catalog, gone, seconds).await;
    }

    // when: tombstones are forgotten at most two at a time
    assert_eq!(forget_long_gone(catalog, 9_000, 2).await, 2);

    // then: the newest is still named as held though gone
    assert_eq!(
        held_though_tombstoned_by(catalog, outline).await,
        vec![newest]
    );
    // and: the next batch forgets it
    assert_eq!(forget_long_gone(catalog, 9_000, 2).await, 1);
}

async fn listed(catalog: &Committing<'_, impl OutlineCatalog>) -> Vec<OutlineSummary> {
    catalog
        .in_project(&ProjectLink::from("project_1"))
        .await
        .expect("listing should succeed")
}

pub async fn a_forgotten_outline_heard_of_late_is_not_remembered_again(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: a forgotten outline
    let gone = a_summary(OutlineId::generate(clock::at(1_000)), "project_1");
    catalog
        .remember(&gone)
        .await
        .expect("remembering should succeed");
    catalog
        .forget(&gone.id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");

    // when: it is remembered again
    catalog
        .remember(&gone)
        .await
        .expect("remembering should succeed");

    // then: it is not listed
    assert!(
        listed(catalog).await.is_empty(),
        "what was forgotten stays forgotten, however late or new a summary of it comes"
    );
}

pub async fn outline_tombstones_are_forgotten_oldest_first_and_at_most_so_many(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: three forgotten outlines
    let (older, newer, latest) = (
        a_summary(OutlineId::generate(clock::at(1_000)), "project_1"),
        a_summary(OutlineId::generate(clock::at(2_000)), "project_1"),
        a_summary(OutlineId::generate(clock::at(3_000)), "project_1"),
    );
    for (summary, laid) in [(&newer, 6_000), (&older, 5_000), (&latest, 9_000)] {
        catalog
            .forget(&summary.id, clock::at(laid))
            .await
            .expect("forgetting should succeed");
    }

    // when: outline tombstones are forgotten one at a time
    let forgotten = catalog
        .forget_tombstones_laid_before(clock::at(8_000), 1)
        .await
        .expect("forgetting tombstones should succeed");
    // and: the outlines are remembered again
    for summary in [&older, &newer, &latest] {
        catalog
            .remember(summary)
            .await
            .expect("remembering should succeed");
    }

    // then: one tombstone is forgotten
    assert_eq!(forgotten, 1);
    // and: only the oldest outline is listed again
    assert_eq!(
        listed(catalog).await,
        vec![older],
        "only the oldest tombstone is gone, so only it can be remembered again"
    );
}

pub async fn a_transaction_reads_what_it_wrote_before_it_commits(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: a transaction that indexes an outline as holding a scene and marks the scene gone
    let outline = OutlineId::generate(clock::at(1_000));
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .holds(
            &mut transaction,
            outline,
            INDEXED.fetch_add(1, Ordering::Relaxed),
            &[Attachment::scene("scene_1")],
        )
        .await
        .expect("holding should succeed");
    uncommitted
        .lay_tombstone(
            &mut transaction,
            &Attachment::scene("scene_1"),
            clock::at(2_000),
        )
        .await
        .expect("laying a tombstone should succeed");

    // when: the same transaction asks before it commits
    let holding = uncommitted
        .outlines_holding(&mut transaction, &Attachment::scene("scene_1"))
        .await
        .expect("asking should succeed");
    let gone = uncommitted
        .held_though_tombstoned(&mut transaction, outline)
        .await
        .expect("asking should succeed");

    // then: it sees the outline holding the scene, and the scene gone
    assert_eq!(
        holding,
        vec![outline],
        "a listener reads in its own transaction, so it must see its own writes"
    );
    assert_eq!(gone, vec![Attachment::scene("scene_1")]);
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: an outline remembered and indexed as holding a scene
    let kept = a_summary(OutlineId::generate(clock::at(1_000)), "project_1");
    catalog
        .remember(&kept)
        .await
        .expect("remembering should succeed");
    catalog
        .holds(kept.id, &[Attachment::scene("scene_1")])
        .await
        .expect("holding should succeed");
    // and: a transaction remembering another outline, indexing the first anew, marking its scene gone and forgetting it
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .remember(
            &mut transaction,
            &a_summary(OutlineId::generate(clock::at(2_000)), "project_1"),
        )
        .await
        .expect("remembering should succeed");
    uncommitted
        .holds(
            &mut transaction,
            kept.id,
            INDEXED.fetch_add(1, Ordering::Relaxed),
            &[Attachment::scene("scene_2")],
        )
        .await
        .expect("holding should succeed");
    uncommitted
        .lay_tombstone(
            &mut transaction,
            &Attachment::scene("scene_1"),
            clock::at(3_000),
        )
        .await
        .expect("laying a tombstone should succeed");
    uncommitted
        .forget(&mut transaction, &kept.id, clock::at(3_000))
        .await
        .expect("forgetting should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: only the first outline is listed
    assert_eq!(
        catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed"),
        vec![kept.clone()]
    );
    // and: it is still found by its scene
    assert_eq!(
        catalog
            .outlines_holding(&Attachment::scene("scene_1"))
            .await
            .expect("asking should succeed"),
        vec![kept.id]
    );
    // and: nothing it holds is gone
    assert!(
        catalog
            .held_though_tombstoned(kept.id)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

pub async fn outline_tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand(
    catalog: &Committing<'_, impl OutlineCatalog>,
) {
    // given: a forgotten outline
    let gone = a_summary(OutlineId::generate(clock::at(1_000)), "project_1");
    catalog
        .forget(&gone.id, clock::at(5_000))
        .await
        .expect("forgetting should succeed");
    // and: a transaction forgetting its tombstone
    let mut transaction = catalog.begun().await;
    catalog
        .tombstones()
        .forget_laid_before(&mut transaction, clock::at(8_000), 10)
        .await
        .expect("forgetting tombstones should succeed");

    // when: the transaction is dropped
    drop(transaction);
    // and: the outline is remembered again
    catalog
        .remember(&gone)
        .await
        .expect("remembering should succeed");

    // then: it is not listed
    assert!(
        catalog
            .in_project(&ProjectLink::from("project_1"))
            .await
            .expect("listing should succeed")
            .is_empty()
    );
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!($workbench, an_index_at_the_version_kept_writes_it_again);
        $crate::catalog_conformance_case!(
            $workbench,
            every_outline_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_outline_whose_index_version_is_forgotten_takes_any_version_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_transaction_reads_what_it_wrote_before_it_commits
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_older_index_heard_after_a_newer_one_changes_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            outline_tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_outline_heard_of_late_is_not_remembered_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            outline_tombstones_are_forgotten_oldest_first_and_at_most_so_many
        );
        $crate::catalog_conformance_case!($workbench, a_forgotten_outline_takes_its_scenes_with_it);
        $crate::catalog_conformance_case!(
            $workbench,
            outlines_that_removed_a_section_long_ago_are_found_those_removed_first_first
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_outline_that_remembers_no_removed_section_is_not_found_and_not_kept
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_outline_takes_its_removals_with_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            forgetting_an_outline_nobody_opened_is_harmless
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_remembered_outline_is_listed_in_its_project
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_that_never_opened_an_outline_lists_nothing
        );
        $crate::catalog_conformance_case!($workbench, outlines_of_other_projects_are_not_listed);
        $crate::catalog_conformance_case!(
            $workbench,
            remembering_the_same_outline_again_replaces_what_was_there
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_lists_its_outlines_in_a_settled_order
        );
        $crate::catalog_conformance_case!($workbench, a_scene_nobody_placed_is_in_no_outline);
        $crate::catalog_conformance_case!(
            $workbench,
            an_attached_scene_names_the_outline_holding_it
        );
        $crate::catalog_conformance_case!($workbench, a_scene_may_sit_in_more_than_one_outline);
        $crate::catalog_conformance_case!(
            $workbench,
            what_an_outline_holds_is_replaced_not_added_to
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_stays_is_kept_what_left_is_dropped_and_what_came_is_added
        );
        $crate::catalog_conformance_case!(
            $workbench,
            one_outline_letting_a_scene_go_leaves_the_others_holding_it
        );
        $crate::catalog_conformance_case!($workbench, everything_in_an_outline_names_it);
        $crate::catalog_conformance_case!($workbench, nothing_held_is_gone_until_marked);
        $crate::catalog_conformance_case!($workbench, a_held_scene_marked_gone_is_named);
        $crate::catalog_conformance_case!(
            $workbench,
            a_scene_marked_gone_before_it_was_held_is_named
        );
        $crate::catalog_conformance_case!($workbench, a_gone_scene_let_go_is_no_longer_named);
        $crate::catalog_conformance_case!(
            $workbench,
            marking_the_same_scene_gone_twice_is_harmless
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_gone_idea_is_not_mistaken_for_a_scene_of_the_same_id
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_tombstone_names_nothing_and_a_later_one_still_does
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_tombstone_is_laid_once_when_what_it_marks_first_went
        );
        $crate::catalog_conformance_case!(
            $workbench,
            tombstones_are_forgotten_oldest_first_and_at_most_so_many
        );
    };
}
