use std::collections::HashSet;

use comments_core::{
    About, Asked, CatalogError, CataloguedComment, CommentBlock, CommentCatalog, CommentId,
    CommentRun, CommentText, Counted, LiveWorkPlace, Order, Page, Places, ProjectLink,
    ReadingCopyLink, ReadingCopyPlace, SceneLink, SectionLink, Status, Subject, Visibility,
    WithTheirComments,
};
use eventsourcing::{AccountId, Agent, GuestId};
use time::OffsetDateTime;
use transactions::Tried;

use crate::workbench::Committing;

impl<C: CommentCatalog> Committing<'_, C> {
    pub async fn keep_piece(&self, piece: &CataloguedComment) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep(transaction, piece)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_piece(&self, piece: &CommentId) -> Result<Option<Subject>, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, piece)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn lay_tombstone_of_writer(
        &self,
        writer: &Agent,
        with_their_comments: WithTheirComments,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .lay_tombstone_of_writer(transaction, writer, with_their_comments, at)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_writer_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget_writer_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

fn ada() -> Agent {
    Agent::Account(AccountId::from("account_ada"))
}

fn bea() -> Agent {
    Agent::Account(AccountId::from("account_bea"))
}

fn saying(text: &str) -> CommentText {
    CommentText::new(vec![CommentBlock::Paragraph(vec![CommentRun::Text {
        text: text.to_owned(),
        emphasis: false,
        strong: false,
        link: None,
    }])])
    .expect("a plain comment is fine")
}

fn in_copy(copy: &str, place: ReadingCopyPlace) -> About {
    About::ReadingCopy {
        reading_copy: ReadingCopyLink::from(copy),
        place,
    }
}

fn on_scene(scene: &str) -> ReadingCopyPlace {
    ReadingCopyPlace::Scene(SceneLink::from(scene))
}

fn on_section(section: &str) -> ReadingCopyPlace {
    ReadingCopyPlace::Section(SectionLink::from(section))
}

/// Ada's draft in the loom copy of the loom project, written at a time.
fn a_draft(about: About, written_at: i64) -> CataloguedComment {
    CataloguedComment {
        id: CommentId::generate(at(written_at)),
        project: ProjectLink::from("project_loom"),
        about,
        visibility: Visibility::Members,
        text: Some(saying("Slow.")),
        written_by: ada(),
        written_at: at(written_at),
        submitted_at: None,
        edited: false,
        done: false,
        in_the_trash: false,
    }
}

fn a_comment_for_the_readers(mut piece: CataloguedComment) -> CataloguedComment {
    piece.visibility = Visibility::Readers;
    piece
}

fn a_comment_for_its_writer_alone(mut piece: CataloguedComment) -> CataloguedComment {
    piece.visibility = Visibility::Private;
    piece
}

fn submitted_at(mut piece: CataloguedComment, seconds: i64) -> CataloguedComment {
    piece.submitted_at = Some(at(seconds));
    piece
}

fn by(mut piece: CataloguedComment, writer: Agent) -> CataloguedComment {
    piece.written_by = writer;
    piece
}

fn in_project(mut piece: CataloguedComment, project: &str) -> CataloguedComment {
    piece.project = ProjectLink::from(project);
    piece
}

fn done(mut piece: CataloguedComment) -> CataloguedComment {
    piece.done = true;
    piece
}

async fn kept(catalog: &Committing<'_, impl CommentCatalog>, pieces: &[&CataloguedComment]) {
    for piece in pieces {
        catalog
            .keep_piece(piece)
            .await
            .expect("keeping should succeed");
    }
}

fn ids(pieces: &[CataloguedComment]) -> Vec<CommentId> {
    pieces.iter().map(|piece| piece.id).collect()
}

fn in_the_loom() -> Asked {
    Asked {
        project: Some("project_loom".to_owned()),
        ..Asked::default()
    }
}

async fn submitted(
    catalog: &Committing<'_, impl CommentCatalog>,
    asked: &Asked,
    status: Option<Status>,
    page: &Page,
) -> Vec<CommentId> {
    ids(&catalog
        .uncommitted()
        .submitted(asked, status, page)
        .await
        .expect("asking should succeed"))
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a piece kept
    let kept_before = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10);
    kept(catalog, &[&kept_before]).await;

    // when: in a transaction that is dropped, another piece is kept and the first forgotten
    {
        let mut transaction = catalog.begun().await;
        catalog
            .uncommitted()
            .keep(
                &mut transaction,
                &a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 20),
            )
            .await
            .expect("keeping should succeed");
        catalog
            .uncommitted()
            .forget(&mut transaction, &kept_before.id)
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(
        catalog
            .uncommitted()
            .drafts_of(&in_the_loom(), &ada())
            .await
            .expect("asking should succeed"),
        [kept_before]
    );
}

pub async fn a_piece_kept_in_a_transaction_is_found_there_before_it_commits(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a piece kept in a transaction not finished yet
    let draft = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10);
    let never_kept = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 20);
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .keep(&mut transaction, &draft)
        .await
        .expect("keeping should succeed");

    // when: the same transaction asks for it, and for one never kept
    let found = catalog
        .uncommitted()
        .piece(Some(&mut transaction), &draft.id)
        .await
        .expect("asking should succeed");
    let not_found = catalog
        .uncommitted()
        .piece(Some(&mut transaction), &never_kept.id)
        .await
        .expect("asking should succeed");

    // then: it finds the piece it kept, and not the other
    assert_eq!(found, Some(draft));
    assert_eq!(not_found, None);
}

pub async fn a_piece_kept_again_stands_as_kept_last_and_a_forgotten_one_is_gone(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a draft kept, and another
    let draft = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10);
    let other = a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 20);
    kept(catalog, &[&draft, &other]).await;

    // when: the first is kept again, reworded
    let mut reworded = draft.clone();
    reworded.text = Some(saying("Too slow."));
    kept(catalog, &[&reworded]).await;

    // then: it is found as kept last
    assert_eq!(
        catalog
            .uncommitted()
            .piece(None, &draft.id)
            .await
            .expect("asking should succeed"),
        Some(reworded)
    );

    // when: the other is forgotten
    let forgotten = catalog
        .forget_piece(&other.id)
        .await
        .expect("forgetting should succeed");

    // then: it tells what it was given on, and is not found
    assert_eq!(
        forgotten,
        Some(Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")))
    );
    assert_eq!(
        catalog
            .uncommitted()
            .piece(None, &other.id)
            .await
            .expect("asking should succeed"),
        None
    );
    // and: forgotten again, it tells nothing, as it was not kept
    assert_eq!(
        catalog
            .forget_piece(&other.id)
            .await
            .expect("forgetting should succeed"),
        None
    );
}

pub async fn every_piece_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: three pieces in two projects, one of them submitted
    let pieces = [
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 30),
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10),
            40,
        ),
        in_project(
            a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 20),
            "project_weft",
        ),
    ];
    kept(catalog, &[&pieces[0], &pieces[1], &pieces[2]]).await;
    let mut in_order = ids(&pieces);
    in_order.sort_by_key(CommentId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .uncommitted()
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .uncommitted()
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(
        catalog
            .uncommitted()
            .count()
            .await
            .expect("counting should succeed"),
        3
    );
}

pub async fn the_pieces_asked_for_are_found_together_each_once_and_one_not_kept_left_out(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a draft, a piece submitted, and a third kept
    let draft = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10);
    let given = submitted_at(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 20),
        30,
    );
    let third = a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 40);
    kept(catalog, &[&draft, &given, &third]).await;

    // when: the first two are asked for, one of them twice, with one never kept
    let mut found = catalog
        .uncommitted()
        .pieces(&[given.id, draft.id, CommentId::generate(at(50)), given.id])
        .await
        .expect("asking should succeed");

    // then: both are found, each once, as kept
    found.sort_by_key(|piece| piece.written_at);
    assert_eq!(found, [draft, given]);
}

pub async fn drafts_belong_to_their_writer_alone_where_asked_oldest_first(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: two drafts of ada written in the opposite order they are kept, one in another copy, bea's draft, and ada's comments submitted
    let later = a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 30);
    let earlier = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 10);
    let elsewhere = a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 20);
    let beas = by(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 15),
        bea(),
    );
    let given = submitted_at(a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 5), 6);
    kept(catalog, &[&later, &earlier, &elsewhere, &beas, &given]).await;

    // when: ada's drafts in the loom copy are asked for
    let drafts = catalog
        .uncommitted()
        .drafts_of(
            &Asked {
                subjects: Some(vec![Subject::ReadingCopy(ReadingCopyLink::from(
                    "copy_loom",
                ))]),
                ..Asked::default()
            },
            &ada(),
        )
        .await
        .expect("asking should succeed");

    // then: ada's in it, oldest first, and neither bea's nor what was submitted
    assert_eq!(ids(&drafts), [earlier.id, later.id]);
}

pub async fn comments_submitted_is_narrowed_by_everything_named_and_by_status(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: comments submitted on a scene and a section of the loom copy, bea's on the weft copy, one done, one in another project, and a draft
    let on_harbour = submitted_at(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 1),
        10,
    );
    let on_morning = submitted_at(
        a_draft(in_copy("copy_loom", on_section("section_morning")), 2),
        20,
    );
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 3),
            30,
        ),
        bea(),
    );
    let done_one = done(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 4),
        40,
    ));
    let elsewhere = in_project(
        submitted_at(
            a_draft(in_copy("copy_shuttle", on_scene("scene_harbour")), 5),
            50,
        ),
        "project_shuttle",
    );
    let draft = a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 6);
    kept(
        catalog,
        &[
            &on_harbour,
            &on_morning,
            &beas,
            &done_one,
            &elsewhere,
            &draft,
        ],
    )
    .await;
    let all = Page::default();

    // expect: the project's, every submitted one of it and no draft
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &all).await,
        [on_harbour.id, on_morning.id, beas.id, done_one.id]
    );
    // and: what is pending in it, and what is done
    assert_eq!(
        submitted(catalog, &in_the_loom(), Some(Status::Pending), &all).await,
        [on_harbour.id, on_morning.id, beas.id]
    );
    assert_eq!(
        submitted(catalog, &in_the_loom(), Some(Status::Done), &all).await,
        [done_one.id]
    );
    // and: in the loom copy alone
    let in_the_loom_copy = Asked {
        subjects: Some(vec![Subject::ReadingCopy(ReadingCopyLink::from(
            "copy_loom",
        ))]),
        ..in_the_loom()
    };
    assert_eq!(
        submitted(catalog, &in_the_loom_copy, None, &all).await,
        [on_harbour.id, on_morning.id, done_one.id]
    );
    // and: on the harbour scene or the morning section, in every project
    let at_places = Asked {
        places: Some(Places::Text {
            scenes: vec![SceneLink::from("scene_harbour")],
            sections: vec![SectionLink::from("section_morning")],
        }),
        ..Asked::default()
    };
    assert_eq!(
        submitted(catalog, &at_places, None, &all).await,
        [on_harbour.id, on_morning.id, elsewhere.id]
    );
    // and: given by bea alone
    let by_bea = Asked {
        given_by: Some(vec![bea()]),
        ..in_the_loom()
    };
    assert_eq!(submitted(catalog, &by_bea, None, &all).await, [beas.id]);
}

pub async fn comments_submitted_is_paged_oldest_or_newest_first_and_pieces_submitted_together_follow_the_order_written(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: three pieces submitted together, kept in another order than they were written, and one submitted later
    let written_at = |seconds: i64| a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), seconds);
    let first = submitted_at(written_at(1), 10);
    let second = submitted_at(written_at(2), 10);
    let third = submitted_at(written_at(3), 10);
    let last = submitted_at(written_at(4), 20);
    kept(catalog, &[&third, &first, &last, &second]).await;

    // expect: oldest first, those submitted together in the order written
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        [first.id, second.id, third.id, last.id]
    );
    // and: newest first, two to a page, then the page after the second
    let newest = |after: Option<CommentId>| Page {
        order: Order::Newest,
        after: after.map(|id| id.to_string()),
        at_most: Some(2),
    };
    let page = submitted(catalog, &in_the_loom(), None, &newest(None)).await;
    assert_eq!(page, [last.id, third.id]);
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &newest(Some(page[1]))).await,
        [second.id, first.id]
    );
}

pub async fn what_is_pending_is_counted_by_scene_by_section_and_in_all(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: two pieces pending on a scene, one on a section, one on the whole copy, one done, a draft,
    // and a comment for the readers given on the scene, which is the authors' own and never pending
    for piece in [
        a_comment_for_the_readers(submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 7),
            70,
        )),
        submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 1),
            10,
        ),
        submitted_at(
            a_draft(in_copy("copy_weft", on_scene("scene_harbour")), 2),
            20,
        ),
        submitted_at(
            a_draft(in_copy("copy_loom", on_section("section_morning")), 3),
            30,
        ),
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 4),
            40,
        ),
        done(submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 5),
            50,
        )),
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 6),
    ] {
        kept(catalog, &[&piece]).await;
    }

    // when: what is pending in the project is counted
    let pending = catalog
        .uncommitted()
        .pending(&in_the_loom())
        .await
        .expect("counting should succeed");

    // then: two on the scene, one on the section, and four in all
    assert_eq!(
        pending.scenes,
        [(SceneLink::from("scene_harbour"), 2)].into()
    );
    assert_eq!(
        pending.sections,
        [(SectionLink::from("section_morning"), 1)].into()
    );
    assert_eq!(pending.total, 4);
}

pub async fn a_comment_for_the_readers_is_counted_as_given_but_never_as_not_done(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a comment for the readers and one for the members given on the loom copy
    let for_readers = a_comment_for_the_readers(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    ));
    let comment = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        20,
    );
    kept(catalog, &[&for_readers, &comment]).await;

    // when: the comment for the readers is read back, and the copy counted
    let found = catalog
        .uncommitted()
        .piece(None, &for_readers.id)
        .await
        .expect("finding should succeed");
    let counted = catalog
        .uncommitted()
        .counted_on(
            &[Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))],
            &ada(),
        )
        .await
        .expect("counting should succeed");

    // then: it is a comment for the readers still
    assert_eq!(found, Some(for_readers));
    // and: both are given, the comment alone not done
    assert_eq!((counted[0].submitted, counted[0].not_done), (2, 1));
}

pub async fn where_some_givers_are_asked_for_the_kinds_asked_for_are_held_too_whoever_gave_them(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's comment for the readers and ada's comment given on the loom copy, and bea's comment
    let for_readers = a_comment_for_the_readers(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    ));
    let adas = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        20,
    );
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
            30,
        ),
        bea(),
    );
    kept(catalog, &[&for_readers, &adas, &beas]).await;
    let asked = |visibilities_from_anyone: Vec<Visibility>| Asked {
        given_by: Some(vec![bea()]),
        visibilities_from_anyone,
        ..in_the_loom()
    };

    // when: bea's comments are asked for, with the comments for the readers and without
    let with_comments_for_the_readers = catalog
        .uncommitted()
        .submitted(&asked(vec![Visibility::Readers]), None, &Page::default())
        .await
        .expect("asking should succeed");
    let without = catalog
        .uncommitted()
        .submitted(&asked(Vec::new()), None, &Page::default())
        .await
        .expect("asking should succeed");

    // then: the comment for the readers is held beside hers where asked, ada's comment never
    assert_eq!(
        with_comments_for_the_readers,
        vec![for_readers, beas.clone()]
    );
    assert_eq!(without, vec![beas]);
}

pub async fn nothing_is_found_nor_pending_at_no_places_at_all(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a comment on the whole loom copy, as a section within nothing leaves no places to look at
    let whole = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    );
    kept(catalog, &[&whole]).await;
    let nowhere = Asked {
        places: Some(Places::Text {
            scenes: Vec::new(),
            sections: Vec::new(),
        }),
        ..in_the_loom()
    };

    // expect: nothing is found there, nor pending
    assert!(
        submitted(catalog, &nowhere, None, &Page::default())
            .await
            .is_empty()
    );
    assert_eq!(
        catalog
            .uncommitted()
            .pending(&nowhere)
            .await
            .expect("counting should succeed")
            .total,
        0
    );
}

pub async fn what_is_asked_for_is_narrowed_to_who_sees_it(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: a comment for the readers and one for the members given on the loom copy
    let for_readers = a_comment_for_the_readers(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    ));
    let for_members = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        20,
    );
    kept(catalog, &[&for_readers, &for_members]).await;
    let seen_by = |seen_by: Visibility| Asked {
        seen_by: Some(seen_by),
        ..in_the_loom()
    };

    // expect: each is found where who sees it is asked for, and both where nobody is
    assert_eq!(
        submitted(
            catalog,
            &seen_by(Visibility::Readers),
            None,
            &Page::default()
        )
        .await,
        [for_readers.id]
    );
    assert_eq!(
        submitted(
            catalog,
            &seen_by(Visibility::Members),
            None,
            &Page::default()
        )
        .await,
        [for_members.id]
    );
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        [for_readers.id, for_members.id]
    );
}

pub async fn comments_on_the_live_work_are_found_where_they_lie_beside_those_in_copies(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: comments kept on the loom's live work, on a passage of the harbour scene and on the morning section,
    // one on the harbour scene in the loom copy, and one on another project's live work
    let live_work = |project: &str, place: LiveWorkPlace| About::LiveWork {
        project: ProjectLink::from(project),
        place,
    };
    let on_a_passage = submitted_at(
        a_draft(
            live_work(
                "project_loom",
                LiveWorkPlace::Passage {
                    scene: SceneLink::from("scene_harbour"),
                    quote: "boats".to_owned(),
                },
            ),
            1,
        ),
        1,
    );
    let on_the_section = submitted_at(
        a_draft(
            live_work(
                "project_loom",
                LiveWorkPlace::Section(SectionLink::from("section_morning")),
            ),
            2,
        ),
        2,
    );
    let in_the_copy = submitted_at(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 3),
        3,
    );
    let elsewhere = in_project(
        submitted_at(
            a_draft(
                live_work(
                    "project_fen",
                    LiveWorkPlace::Scene(SceneLink::from("scene_harbour")),
                ),
                4,
            ),
            4,
        ),
        "project_fen",
    );
    kept(
        catalog,
        &[&on_a_passage, &on_the_section, &in_the_copy, &elsewhere],
    )
    .await;

    // when: the loom's harbour scene is asked for, and the loom's live work counted
    let on_the_harbour = Asked {
        places: Some(Places::Text {
            scenes: vec![SceneLink::from("scene_harbour")],
            sections: Vec::new(),
        }),
        ..in_the_loom()
    };
    let found = submitted(catalog, &on_the_harbour, None, &Page::default()).await;
    let the_live_work = Subject::LiveWork(ProjectLink::from("project_loom"));
    let counted = catalog
        .uncommitted()
        .counted_on(std::slice::from_ref(&the_live_work), &ada())
        .await
        .expect("counting should succeed");

    // then: the passage on the live scene is found beside the copy's comment there, and nothing of another project
    assert_eq!(found, [on_a_passage.id, in_the_copy.id]);
    // and: the passage reads back as kept
    assert_eq!(
        catalog
            .uncommitted()
            .piece(None, &on_a_passage.id)
            .await
            .expect("finding should succeed"),
        Some(on_a_passage.clone())
    );
    // and: the loom's live work holds its two comments
    assert_eq!(counted[0].subject, the_live_work);
    assert_eq!(counted[0].submitted, 2);
    // and: asked for as a subject, the live work holds only its own comments
    let on_it = Asked {
        subjects: Some(vec![the_live_work]),
        ..in_the_loom()
    };
    assert_eq!(
        submitted(catalog, &on_it, None, &Page::default()).await,
        [on_a_passage.id, on_the_section.id]
    );
}

pub async fn comments_replied_to_by_anyone_but_their_writer_are_told_apart(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's three comments, one replied to by bea, one by ada herself, one by bea in a reply since erased
    let by_bea = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    );
    let by_ada = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        20,
    );
    let erased = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
        30,
    );
    let reply = |to: &CataloguedComment, n: i64, writer: Agent| {
        by(
            submitted_at(a_draft(About::Comment { comment: to.id }, n), 40),
            writer,
        )
    };
    let bea_replied = reply(&by_bea, 4, bea());
    let ada_replied = reply(&by_ada, 5, ada());
    let erased_reply = CataloguedComment {
        text: None,
        ..reply(&erased, 6, bea())
    };
    kept(
        catalog,
        &[
            &by_bea,
            &by_ada,
            &erased,
            &bea_replied,
            &ada_replied,
            &erased_reply,
        ],
    )
    .await;

    // when: which of them anyone else replied to is asked
    let replied = catalog
        .uncommitted()
        .replied_to_by_others(&[by_bea.id, by_ada.id, erased.id])
        .await
        .expect("asking should succeed");

    // then: only the one bea replied to is found
    assert_eq!(replied, HashSet::from([by_bea.id]));
}

pub async fn a_comment_kept_again_as_seen_by_someone_else_is_found_as_it_is_seen_now(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's comment for herself alone, given on the loom copy
    let only_ada = a_comment_for_its_writer_alone(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    ));
    kept(catalog, &[&only_ada]).await;
    let read_by_bea = Asked {
        read_by: Some(bea()),
        ..in_the_loom()
    };
    let givers = || async {
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed")
    };

    // when: it is kept again as seen by the members
    let widened = CataloguedComment {
        visibility: Visibility::Members,
        ..only_ada.clone()
    };
    kept(catalog, &[&widened]).await;

    // then: bea finds it, and ada is among the givers
    assert_eq!(
        submitted(catalog, &read_by_bea, None, &Page::default()).await,
        [only_ada.id]
    );
    assert_eq!(givers().await, [ada()]);

    // when: it is kept again as seen by ada alone
    kept(catalog, &[&only_ada]).await;

    // then: bea finds nothing, and ada is among no givers
    assert!(
        submitted(catalog, &read_by_bea, None, &Page::default())
            .await
            .is_empty()
    );
    assert!(givers().await.is_empty());
}

pub async fn a_comment_for_its_writer_alone_is_listed_counted_and_pending_for_them_alone(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's comment for herself alone and bea's for the members, both given on a scene of the loom copy,
    // and ada's draft for herself alone
    let only_ada = a_comment_for_its_writer_alone(submitted_at(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 1),
        10,
    ));
    let for_members = by(
        submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 2),
            20,
        ),
        bea(),
    );
    let drafted_for_ada =
        a_comment_for_its_writer_alone(a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 3));
    kept(catalog, &[&only_ada, &for_members, &drafted_for_ada]).await;
    let read_by = |reader: Agent| Asked {
        read_by: Some(reader),
        ..in_the_loom()
    };
    let on_the_copy = [Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))];
    let counted = async |asker: Agent| {
        let counted = catalog
            .uncommitted()
            .counted_on(&on_the_copy, &asker)
            .await
            .expect("counting should succeed");
        (counted[0].submitted, counted[0].not_done)
    };
    let pending = async |asked: Asked| {
        catalog
            .uncommitted()
            .pending(&asked)
            .await
            .expect("counting should succeed")
            .total
    };

    // expect: ada finds both, bea and nobody named only the comment for the members
    assert_eq!(
        submitted(catalog, &read_by(ada()), None, &Page::default()).await,
        [only_ada.id, for_members.id]
    );
    assert_eq!(
        submitted(catalog, &read_by(bea()), None, &Page::default()).await,
        [for_members.id]
    );
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        [for_members.id]
    );
    // and: it is counted as given and pending for ada alone, and for the system, which counts for everyone
    assert_eq!(counted(ada()).await, (2, 2));
    assert_eq!(counted(bea()).await, (1, 1));
    assert_eq!(counted(Agent::System).await, (2, 2));
    assert_eq!(pending(read_by(ada())).await, 2);
    assert_eq!(pending(read_by(bea())).await, 1);
    // and: her draft for herself alone is among her drafts, whoever is named as reading
    assert_eq!(
        ids(&catalog
            .uncommitted()
            .drafts_of(&in_the_loom(), &ada())
            .await
            .expect("asking should succeed")),
        [drafted_for_ada.id]
    );
    // and: ada is among no givers for it
    assert_eq!(
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed"),
        [bea()]
    );
    assert_eq!(
        catalog
            .uncommitted()
            .givers_on(&on_the_copy[0])
            .await
            .expect("asking should succeed"),
        [bea()]
    );
}

pub async fn the_givers_in_a_project_are_listed_in_the_order_they_first_gave_any(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: bea submitting after ada and before ada again, a draft of someone else, and a giver in another project
    let otto = Agent::Account(AccountId::from("account_otto"));
    let hedy = Agent::Account(AccountId::from("account_hedy"));
    for piece in [
        by(
            submitted_at(
                a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
                30,
            ),
            ada(),
        ),
        by(
            submitted_at(
                a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
                20,
            ),
            bea(),
        ),
        by(
            submitted_at(
                a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
                10,
            ),
            ada(),
        ),
        by(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 4),
            otto,
        ),
        in_project(
            by(
                submitted_at(
                    a_draft(in_copy("copy_shuttle", ReadingCopyPlace::Whole), 5),
                    5,
                ),
                hedy,
            ),
            "project_shuttle",
        ),
    ] {
        kept(catalog, &[&piece]).await;
    }

    // expect: ada, who gave first, then bea
    assert_eq!(
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed"),
        [ada(), bea()]
    );
}

pub async fn the_givers_follow_their_pieces_as_they_are_submitted_and_deleted(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada giving first, bea next, ada again later, and otto's draft
    let otto = Agent::Account(AccountId::from("account_otto"));
    let adas_first = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
            10,
        ),
        ada(),
    );
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
            20,
        ),
        bea(),
    );
    let adas_later = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
            30,
        ),
        ada(),
    );
    let ottos = by(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 4),
        otto.clone(),
    );
    kept(catalog, &[&adas_first, &beas, &adas_later, &ottos]).await;
    let givers = || async {
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed")
    };

    // when: ada's first piece is deleted
    catalog
        .forget_piece(&adas_first.id)
        .await
        .expect("forgetting should succeed");
    // then: bea gave first now, and ada after her by the later piece
    assert_eq!(givers().await, [bea(), ada()]);

    // when: bea's only piece is deleted, and otto submits the draft
    catalog
        .forget_piece(&beas.id)
        .await
        .expect("forgetting should succeed");
    kept(catalog, &[&submitted_at(ottos.clone(), 40)]).await;
    // then: bea gave nothing any more, and otto is listed after ada
    assert_eq!(givers().await, [ada(), otto]);
}

pub async fn a_piece_erased_keeps_its_place_without_its_words_and_is_among_no_givers(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's piece given on the loom copy, bea's reply on it, and bea's own piece
    let adas = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    );
    let beas_reply = a_reply(&adas, 20);
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
            30,
        ),
        bea(),
    );
    kept(catalog, &[&adas, &beas_reply, &beas]).await;

    // when: ada's piece is kept again, erased, saying nothing and written by nobody
    let mut erased = adas.clone();
    erased.text = None;
    erased.written_by = Agent::System;
    kept(catalog, &[&erased]).await;

    // then: it is found as erased, in its place among what was given on the copy
    assert_eq!(
        catalog
            .uncommitted()
            .piece(None, &adas.id)
            .await
            .expect("asking should succeed"),
        Some(erased.clone())
    );
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        [adas.id, beas.id]
    );
    // and: ada gave nothing any more, nor did the system, in the project or on the copy
    assert_eq!(
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed"),
        [bea()]
    );
    assert_eq!(
        catalog
            .uncommitted()
            .givers_on(&Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")))
            .await
            .expect("asking should succeed"),
        [bea()]
    );
}

fn in_the_trash(mut piece: CataloguedComment) -> CataloguedComment {
    piece.in_the_trash = true;
    piece
}

pub async fn a_comment_in_the_trash_keeps_its_place_only_while_replies_wait_on_it(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: two of ada's pieces on the loom copy, bea's reply on the first, and both pieces in the trash
    let replied = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    );
    let beas_reply = a_reply(&replied, 20);
    let alone = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        30,
    );
    kept(
        catalog,
        &[
            &in_the_trash(replied.clone()),
            &beas_reply,
            &in_the_trash(alone),
        ],
    )
    .await;

    // then: only the piece bea's reply waits on is listed, and the reply is listed on it
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        [replied.id]
    );
    let on_it = Asked {
        subjects: Some(vec![on_the_piece(&replied)]),
        ..Asked::default()
    };
    assert_eq!(
        submitted(catalog, &on_it, None, &Page::default()).await,
        [beas_reply.id]
    );

    // when: bea's reply goes into the trash too
    kept(catalog, &[&in_the_trash(beas_reply)]).await;

    // then: nothing waits on the piece any more, so neither is listed
    assert_eq!(
        submitted(catalog, &in_the_loom(), None, &Page::default()).await,
        Vec::<CommentId>::new()
    );
    assert_eq!(
        submitted(catalog, &on_it, None, &Page::default()).await,
        Vec::<CommentId>::new()
    );
}

pub async fn a_comment_in_the_trash_is_counted_nowhere_nor_pending_nor_among_givers(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's piece on the loom copy in the trash, and bea's piece there
    let adas = in_the_trash(submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    ));
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
            20,
        ),
        bea(),
    );
    kept(catalog, &[&adas, &beas]).await;
    let copy = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));

    // when: ada counts the copy and asks what is pending in the project
    let counted = catalog
        .uncommitted()
        .counted_on(std::slice::from_ref(&copy), &ada())
        .await
        .expect("counting should succeed");
    let pending = catalog
        .uncommitted()
        .pending(&in_the_loom())
        .await
        .expect("asking should succeed");

    // then: only bea's piece is counted, and pending
    assert_eq!(
        counted,
        [Counted {
            subject: copy.clone(),
            submitted: 1,
            not_done: 1,
            your_drafts: 0,
        }]
    );
    assert_eq!(pending.total, 1);
    // and: only bea gave anything, in the project and on the copy
    assert_eq!(
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed"),
        [bea()]
    );
    assert_eq!(
        catalog
            .uncommitted()
            .givers_on(&copy)
            .await
            .expect("asking should succeed"),
        [bea()]
    );
}

pub async fn what_a_writer_gave_is_found_in_batches_in_every_project_replies_and_all(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's piece in the loom, her piece in the weft project, her reply to bea, and her draft
    let beas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
            10,
        ),
        bea(),
    );
    let in_the_loom = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        20,
    );
    let in_the_weft = in_project(
        submitted_at(
            a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 3),
            30,
        ),
        "project_weft",
    );
    let reply = by(a_reply(&beas, 40), ada());
    let draft = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 50);
    kept(
        catalog,
        &[&beas, &in_the_loom, &in_the_weft, &reply, &draft],
    )
    .await;
    let given_by = |after: Option<CommentId>, at_most: usize| async move {
        catalog
            .uncommitted()
            .given_by(&ada(), after.as_ref(), at_most)
            .await
            .expect("asking should succeed")
    };
    let mut adas = [in_the_loom.id, in_the_weft.id, reply.id];
    adas.sort();

    // when: what ada gave is asked for two at a time
    let first = given_by(None, 2).await;
    let rest = given_by(first.last().copied(), 2).await;

    // then: everything she submitted is found once, in the order of the ids, neither her draft nor bea's
    assert_eq!(first, adas[..2]);
    assert_eq!(rest, adas[2..]);
    // and: going on after the last finds nothing more
    assert!(given_by(rest.last().copied(), 2).await.is_empty());
}

pub async fn the_pieces_on_a_subject_are_found_in_batches_drafts_and_all(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: in the loom copy a draft and two pieces given, and in the weft copy one more
    let in_the_loom = [
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 2),
            10,
        ),
        by(
            submitted_at(
                a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
                20,
            ),
            bea(),
        ),
    ];
    let in_the_weft = submitted_at(
        a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 4),
        30,
    );
    kept(
        catalog,
        &in_the_loom.iter().chain([&in_the_weft]).collect::<Vec<_>>(),
    )
    .await;
    let loom = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));
    let found = |at_most| {
        let loom = loom.clone();
        async move {
            catalog
                .uncommitted()
                .pieces_on(&loom, None, at_most)
                .await
                .expect("asking should succeed")
        }
    };

    // expect: no more than asked at once
    assert_eq!(found(2).await.len(), 2);
    // and: all of the loom copy's in the order of their ids, the draft among them, and none of the weft copy's
    let all = found(10).await;
    let mut expected: Vec<CommentId> = in_the_loom.iter().map(|piece| piece.id).collect();
    expected.sort();
    assert_eq!(all, expected);
    // and: going on after the first, the rest
    assert_eq!(
        catalog
            .uncommitted()
            .pieces_on(&loom, Some(&expected[0]), 10)
            .await
            .expect("asking should succeed"),
        expected[1..]
    );
}

pub async fn the_drafts_on_a_subject_by_anyone_are_found_and_nothing_given(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: in the loom copy ada's and bea's drafts and a piece given, and in the weft copy a draft
    let adas = a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1);
    let beas = by(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 2),
        bea(),
    );
    let given = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
        10,
    );
    let elsewhere = a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 4);
    kept(catalog, &[&adas, &beas, &given, &elsewhere]).await;
    let loom = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));

    // when: the loom copy's drafts are asked for
    let mut found = catalog
        .uncommitted()
        .drafts_on(&loom, None, 10)
        .await
        .expect("asking should succeed");
    found.sort();

    // then: ada's and bea's, and neither what was given nor the weft copy's
    let mut expected = vec![adas.id, beas.id];
    expected.sort();
    assert_eq!(found, expected);
    // and: no more than asked
    assert_eq!(
        catalog
            .uncommitted()
            .drafts_on(&loom, None, 1)
            .await
            .expect("asking should succeed")
            .len(),
        1
    );
}

pub async fn each_subject_counts_what_is_submitted_what_is_not_done_and_the_drafts_of_the_asker_in_the_order_asked(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: in the loom copy two pieces not done, one done, a draft of ada and one of bea; in the weft copy one draft of ada
    for piece in [
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
            10,
        ),
        submitted_at(
            a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 2),
            20,
        ),
        done(submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
            30,
        )),
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 4),
        by(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 5),
            bea(),
        ),
        a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 6),
    ] {
        kept(catalog, &[&piece]).await;
    }
    let copy = |named: &str| Subject::ReadingCopy(ReadingCopyLink::from(named));

    // when: ada counts the weft, the loom and the shuttle copy
    let counted = catalog
        .uncommitted()
        .counted_on(
            &[copy("copy_weft"), copy("copy_loom"), copy("copy_shuttle")],
            &ada(),
        )
        .await
        .expect("counting should succeed");

    // then: each in the order asked, the shuttle copy holding nothing
    assert_eq!(
        counted,
        [
            Counted {
                subject: copy("copy_weft"),
                submitted: 0,
                not_done: 0,
                your_drafts: 1,
            },
            Counted {
                subject: copy("copy_loom"),
                submitted: 3,
                not_done: 2,
                your_drafts: 1,
            },
            Counted {
                subject: copy("copy_shuttle"),
                submitted: 0,
                not_done: 0,
                your_drafts: 0,
            },
        ]
    );
}

/// Bea's reply to a piece, given on it in the same project, sent at a time.
fn a_reply(to: &CataloguedComment, sent_at: i64) -> CataloguedComment {
    CataloguedComment {
        id: CommentId::generate(at(sent_at)),
        project: to.project.clone(),
        about: About::Comment { comment: to.id },
        visibility: Visibility::Members,
        text: Some(saying("Agreed.")),
        written_by: bea(),
        written_at: at(sent_at),
        submitted_at: Some(at(sent_at)),
        edited: false,
        done: false,
        in_the_trash: false,
    }
}

pub async fn the_givers_on_a_subject_are_whoever_gave_comments_or_replied_there(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's comment on the loom and bea's reply to it, otto's draft there,
    // and hedy's comment on the weft, which bea replied to as well
    let otto = Agent::Account(AccountId::from("account_otto"));
    let hedy = Agent::Account(AccountId::from("account_hedy"));
    let adas = by(
        submitted_at(
            a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
            10,
        ),
        ada(),
    );
    let hedys = by(
        submitted_at(
            a_draft(in_copy("copy_weft", ReadingCopyPlace::Whole), 2),
            10,
        ),
        hedy.clone(),
    );
    let ottos = by(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
        otto,
    );
    kept(
        catalog,
        &[
            &adas,
            &a_reply(&adas, 20),
            &ottos,
            &hedys,
            &a_reply(&hedys, 30),
        ],
    )
    .await;
    let givers_on = |subject: Subject| async move {
        let mut givers = catalog
            .uncommitted()
            .givers_on(&subject)
            .await
            .expect("asking should succeed");
        givers.sort_by_key(ToString::to_string);

        givers
    };
    let copy = |copy: &str| Subject::ReadingCopy(ReadingCopyLink::from(copy));

    // expect: on the loom ada, who commented, and bea, who replied there, but not otto, who only drafted
    assert_eq!(givers_on(copy("copy_loom")).await, [ada(), bea()]);
    // and: on the weft hedy and bea, and on a copy nobody gave on nobody
    assert_eq!(givers_on(copy("copy_weft")).await, [bea(), hedy]);
    assert!(givers_on(copy("copy_shuttle")).await.is_empty());
    // and: on ada's comment bea, who replied to it
    assert_eq!(givers_on(on_the_piece(&adas)).await, [bea()]);
}

fn a_page(order: Order, after: Option<&CataloguedComment>, at_most: Option<usize>) -> Page {
    Page {
        order,
        after: after.map(|piece| piece.id.to_string()),
        at_most,
    }
}

fn on_the_piece(piece: &CataloguedComment) -> Subject {
    Subject::Comment(piece.id)
}

pub async fn the_replies_to_a_piece_are_asked_for_on_it_in_the_order_sent_paged_and_counted(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: three comments given, three replies on the first and one on the second
    let root = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 1),
        10,
    );
    let other = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 2),
        11,
    );
    let lonely = submitted_at(
        a_draft(in_copy("copy_loom", ReadingCopyPlace::Whole), 3),
        12,
    );
    let replies = [a_reply(&root, 20), a_reply(&root, 30), a_reply(&root, 40)];
    let on_the_other = a_reply(&other, 25);
    kept(
        catalog,
        &[&root, &other, &lonely, &on_the_other]
            .into_iter()
            .chain(replies.iter())
            .collect::<Vec<_>>(),
    )
    .await;
    let on_the_root = Asked {
        subjects: Some(vec![on_the_piece(&root)]),
        ..Asked::default()
    };

    // expect: what is given on the first is its replies, in the order sent, and nothing else
    assert_eq!(
        submitted(
            catalog,
            &on_the_root,
            None,
            &a_page(Order::Oldest, None, None)
        )
        .await,
        ids(&replies)
    );
    // and: newest first, the other way round
    let mut newest = ids(&replies);
    newest.reverse();
    assert_eq!(
        submitted(
            catalog,
            &on_the_root,
            None,
            &a_page(Order::Newest, None, None)
        )
        .await,
        newest
    );
    // and: a page at a time, after the reply named
    assert_eq!(
        submitted(
            catalog,
            &on_the_root,
            None,
            &a_page(Order::Oldest, Some(&replies[0]), Some(1))
        )
        .await,
        vec![replies[1].id]
    );
    // and: each piece counts what is given on it
    let counted = catalog
        .uncommitted()
        .counted_on(
            &[
                on_the_piece(&root),
                on_the_piece(&other),
                on_the_piece(&lonely),
            ],
            &ada(),
        )
        .await
        .expect("counting should succeed");
    assert_eq!(
        counted
            .iter()
            .map(|counted| counted.submitted)
            .collect::<Vec<_>>(),
        vec![3, 1, 0]
    );
}

pub async fn replies_are_left_out_where_no_subject_is_named_and_of_whoever_gave_comments(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's comment on a scene, pending, and bea's reply to it, bea having given nothing else
    let root = submitted_at(
        a_draft(in_copy("copy_loom", on_scene("scene_harbour")), 1),
        10,
    );
    let reply = a_reply(&root, 20);
    kept(catalog, &[&root, &reply]).await;
    let loom = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));

    // expect: the comments asked for in the project is the comment alone
    assert_eq!(
        submitted(
            catalog,
            &in_the_loom(),
            None,
            &a_page(Order::Oldest, None, None)
        )
        .await,
        vec![root.id]
    );
    // and: only the comment is pending, on its scene and in all
    let pending = catalog
        .uncommitted()
        .pending(&in_the_loom())
        .await
        .expect("counting should succeed");
    assert_eq!(pending.total, 1);
    assert_eq!(
        pending.scenes.get(&SceneLink::from("scene_harbour")),
        Some(&1)
    );
    // and: the copy holds the comment alone
    let counted = catalog
        .uncommitted()
        .counted_on(std::slice::from_ref(&loom), &ada())
        .await
        .expect("counting should succeed");
    assert_eq!((counted[0].submitted, counted[0].not_done), (1, 1));
    // and: whoever only replied gave no comments
    assert_eq!(
        catalog
            .uncommitted()
            .givers_in(&ProjectLink::from("project_loom"))
            .await
            .expect("asking should succeed"),
        vec![ada()]
    );
    // and: the copy's pieces to be swept are the comment, and the comment's are its reply
    let pieces_on = |subject: Subject| async move {
        catalog
            .uncommitted()
            .pieces_on(&subject, None, 10)
            .await
            .expect("asking should succeed")
    };
    assert_eq!(pieces_on(loom).await, vec![root.id]);
    assert_eq!(pieces_on(on_the_piece(&root)).await, vec![reply.id]);
}

fn priya() -> Agent {
    Agent::Guest(GuestId::from("guest_priya"))
}

async fn what_gone_writer_asked_for_comments(
    catalog: &Committing<'_, impl CommentCatalog>,
    writer: &Agent,
) -> Option<WithTheirComments> {
    catalog
        .uncommitted()
        .what_gone_writer_asked_for_comments(None, writer)
        .await
        .expect("asking should succeed")
}

pub async fn a_writer_gone_is_told_apart_from_one_who_is_not_and_their_first_tombstone_holds(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada gone asking for her comments to be erased, and priya gone keeping hers
    catalog
        .lay_tombstone_of_writer(&ada(), WithTheirComments::Erase, at(10))
        .await
        .expect("laying should succeed");
    catalog
        .lay_tombstone_of_writer(&priya(), WithTheirComments::Keep, at(20))
        .await
        .expect("laying should succeed");
    // and: bea's tombstone laid in a transaction that is dropped
    let mut dropped = catalog.begun().await;
    catalog
        .uncommitted()
        .lay_tombstone_of_writer(&mut dropped, &bea(), WithTheirComments::Keep, at(30))
        .await
        .expect("laying should succeed");
    assert_eq!(
        catalog
            .uncommitted()
            .what_gone_writer_asked_for_comments(Some(&mut dropped), &bea())
            .await
            .expect("asking should succeed"),
        Some(WithTheirComments::Keep),
        "the transaction that laid it finds it before it commits"
    );
    drop(dropped);

    // when: ada's tombstone is laid again, keeping her comments
    catalog
        .lay_tombstone_of_writer(&ada(), WithTheirComments::Keep, at(40))
        .await
        .expect("laying should succeed");

    // then: each gone writer's tombstone tells what they asked first
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &ada()).await,
        Some(WithTheirComments::Erase)
    );
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &priya()).await,
        Some(WithTheirComments::Keep)
    );
    // and: bea, whose tombstone was never committed, is not gone
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &bea()).await,
        None
    );
}

pub async fn old_writer_tombstones_are_forgotten_oldest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl CommentCatalog>,
) {
    // given: ada's tombstone laid first, priya's next and bea's last
    for (writer, laid_at) in [(ada(), 10), (priya(), 20), (bea(), 30)] {
        catalog
            .lay_tombstone_of_writer(&writer, WithTheirComments::Erase, at(laid_at))
            .await
            .expect("laying should succeed");
    }

    // when: those laid before bea's are forgotten, one at a time
    let first = catalog
        .forget_writer_tombstones_laid_before(at(30), 1)
        .await
        .expect("forgetting should succeed");

    // then: only the oldest was forgotten
    assert_eq!(first, 1);
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &ada()).await,
        None
    );
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &priya()).await,
        Some(WithTheirComments::Erase)
    );
    // and: asked again, the next goes, and bea's, laid at the time asked, stays
    assert_eq!(
        catalog
            .forget_writer_tombstones_laid_before(at(30), 10)
            .await
            .expect("forgetting should succeed"),
        1
    );
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &priya()).await,
        None
    );
    assert_eq!(
        what_gone_writer_asked_for_comments(catalog, &bea()).await,
        Some(WithTheirComments::Erase)
    );
}

macro_rules! comments_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::comments_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! comments_conformance_tests {
    ($workbench:ty) => {
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            every_piece_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_piece_kept_in_a_transaction_is_found_there_before_it_commits
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_comment_for_the_readers_is_counted_as_given_but_never_as_not_done
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            what_is_asked_for_is_narrowed_to_who_sees_it
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            comments_on_the_live_work_are_found_where_they_lie_beside_those_in_copies
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_comment_for_its_writer_alone_is_listed_counted_and_pending_for_them_alone
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_comment_kept_again_as_seen_by_someone_else_is_found_as_it_is_seen_now
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            comments_replied_to_by_anyone_but_their_writer_are_told_apart
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            nothing_is_found_nor_pending_at_no_places_at_all
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            where_some_givers_are_asked_for_the_kinds_asked_for_are_held_too_whoever_gave_them
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_piece_kept_again_stands_as_kept_last_and_a_forgotten_one_is_gone
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            drafts_belong_to_their_writer_alone_where_asked_oldest_first
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            comments_submitted_is_narrowed_by_everything_named_and_by_status
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            comments_submitted_is_paged_oldest_or_newest_first_and_pieces_submitted_together_follow_the_order_written
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            what_is_pending_is_counted_by_scene_by_section_and_in_all
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_pieces_asked_for_are_found_together_each_once_and_one_not_kept_left_out
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_givers_in_a_project_are_listed_in_the_order_they_first_gave_any
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_givers_follow_their_pieces_as_they_are_submitted_and_deleted
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_givers_on_a_subject_are_whoever_gave_comments_or_replied_there
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_piece_erased_keeps_its_place_without_its_words_and_is_among_no_givers
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            what_a_writer_gave_is_found_in_batches_in_every_project_replies_and_all
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_pieces_on_a_subject_are_found_in_batches_drafts_and_all
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_drafts_on_a_subject_by_anyone_are_found_and_nothing_given
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            each_subject_counts_what_is_submitted_what_is_not_done_and_the_drafts_of_the_asker_in_the_order_asked
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            the_replies_to_a_piece_are_asked_for_on_it_in_the_order_sent_paged_and_counted
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            replies_are_left_out_where_no_subject_is_named_and_of_whoever_gave_comments
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_writer_gone_is_told_apart_from_one_who_is_not_and_their_first_tombstone_holds
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            old_writer_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_comment_in_the_trash_keeps_its_place_only_while_replies_wait_on_it
        );
        $crate::comments_suite::comments_conformance_case!(
            $workbench,
            a_comment_in_the_trash_is_counted_nowhere_nor_pending_nor_among_givers
        );
    };
}

pub(crate) use {comments_conformance_case, comments_conformance_tests};
