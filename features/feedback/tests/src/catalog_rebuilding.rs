use eventsourcing::{AccountId, Agent, AggregateId, EventStore, Version};
use feedback_core::{
    About, CataloguedFeedback, Comment, CommentBlock, CommentRun, FeedbackCatalog, FeedbackEvent,
    FeedbackId, KIND, ProjectLink, ReadingCopyLink, ReadingCopyPlace, SceneLink, Subject,
    Visibility,
};
use feedback_messaging::{
    CatalogueFeedbackListener, CatalogueWatchesListener, FEEDBACK_CATALOG, FEEDBACK_CATALOG_SHAPE,
    WATCH_CATALOG, WATCH_CATALOG_SHAPE,
};
use inbox::KeptHandler;
use readings_support::KnownReadingCopies;
use rebuilds_support::{RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::support;
use crate::support::{NOW, READING_COPY};
use crate::wiring;
use crate::wiring::Fed;

impl Fed {
    async fn rebuild_started(&self, list: &'static str, listener: &'static str, shape: u32) {
        let mut run = Run::never(list, &[listener], "feedback", shape);
        run.start(
            StartedBy::Operator {
                account: "account_ada".to_owned(),
            },
            0,
            clock::at(NOW),
        );
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            self.rebuilds()
                .keep(&mut transaction, &run, None)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }

    async fn rebuilt(&self, list: &str) -> u64 {
        self.rebuilding().carry_out().await.expect("a round");
        let run = self
            .rebuilds()
            .run_of(list)
            .await
            .expect("reading")
            .expect("a run");
        assert_eq!(run.rebuild.standing, Standing::UpToDate);

        run.rebuild.done
    }

    async fn catalogued(&self, piece: &str) -> Option<CataloguedFeedback> {
        self.catalog()
            .piece(None, &piece.parse().expect("a piece id"))
            .await
            .expect("looking should succeed")
    }
}

fn a_stray_piece() -> CataloguedFeedback {
    CataloguedFeedback {
        id: FeedbackId::generate(clock::at(NOW - 60)),
        project: ProjectLink::from("project_loom"),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyLink::from(READING_COPY),
            place: ReadingCopyPlace::Scene(SceneLink::from("scene_harbour")),
        },
        visibility: Visibility::Members,
        comment: Some(
            Comment::new(vec![CommentBlock::Paragraph(vec![CommentRun::Text {
                text: "A stray.".to_owned(),
                emphasis: false,
                strong: false,
                link: None,
            }])])
            .expect("a plain comment"),
        ),
        written_by: Agent::Account(AccountId::from("account_ada")),
        written_at: clock::at(NOW - 60),
        submitted_at: None,
        edited: false,
        done: false,
    }
}

fn the_copy() -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY))
}

#[tokio::test]
async fn a_rebuild_catalogues_every_piece_and_forgets_what_has_no_stream() {
    // given: a draft whose catalog entry was never written
    let feedback = wiring::a_workbench().await;
    let ada = support::unsettled_as(&feedback, "account_ada");
    let drafted = support::drafted(&ada, support::a_passage(), support::saying("Slow.")).await;
    assert!(feedback.catalogued(&drafted.id).await.is_none());
    // and: an entry kept for a piece nobody ever recorded
    let stray = a_stray_piece();
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    feedback
        .catalog()
        .keep(&mut transaction, &stray)
        .await
        .expect("keeping should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the feedback catalog to be rebuilt
    feedback
        .rebuild_started(
            FEEDBACK_CATALOG,
            CatalogueFeedbackListener::NAME,
            FEEDBACK_CATALOG_SHAPE,
        )
        .await;

    // when: the chore comes round
    let done = feedback.rebuilt(FEEDBACK_CATALOG).await;

    // then: the draft is catalogued
    assert!(feedback.catalogued(&drafted.id).await.is_some());
    // and: the stray entry is forgotten
    assert!(feedback.catalogued(&stray.id.to_string()).await.is_none());
    // and: both were walked
    assert_eq!(done, 2);
}

#[tokio::test]
async fn a_rebuild_asks_for_a_piece_about_something_gone_to_be_erased() {
    // given: ada's draft, catalogued
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    let drafted = support::drafted(&ada, support::a_passage(), support::saying("Slow.")).await;
    assert!(feedback.catalogued(&drafted.id).await.is_some());
    // and: its copy gone without the sweep having found the draft
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    feedback
        .copies()
        .forget(&mut transaction, READING_COPY, clock::at(NOW))
        .await
        .expect("forgetting should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the feedback catalog to be rebuilt
    feedback
        .rebuild_started(
            FEEDBACK_CATALOG,
            CatalogueFeedbackListener::NAME,
            FEEDBACK_CATALOG_SHAPE,
        )
        .await;

    // when: the chore comes round, and what it asked for is heard
    feedback.rebuilt(FEEDBACK_CATALOG).await;
    feedback.settle().await;

    // then: the draft is no longer catalogued
    assert!(feedback.catalogued(&drafted.id).await.is_none());
    // and: its events collapsed into one snapshot of it deleted
    let kept = feedback
        .events()
        .read_from(
            None,
            &AggregateId::from(drafted.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    match &kept[..] {
        [only] => match &only.event {
            FeedbackEvent::Snapshotted { deleted, .. } => assert!(deleted),
            other => panic!("a snapshot was expected, not {other:?}"),
        },
        _ => panic!("only the snapshot of the erased piece stays"),
    }
}

#[tokio::test]
async fn a_rebuild_keeps_what_each_account_watches_and_forgets_what_has_no_stream() {
    // given: bea watching the copy, the list never told
    let feedback = wiring::a_workbench().await;
    feedback
        .watch(&the_copy(), &Agent::Account(AccountId::from("account_bea")))
        .await
        .expect("watching should succeed");
    // and: an account kept as watching the copy, whose watches were never recorded
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    feedback
        .watchers()
        .keep(
            &mut transaction,
            &AccountId::from("account_stray"),
            &[the_copy()],
        )
        .await
        .expect("keeping should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the list of who watches what to be rebuilt
    feedback
        .rebuild_started(
            WATCH_CATALOG,
            CatalogueWatchesListener::NAME,
            WATCH_CATALOG_SHAPE,
        )
        .await;

    // when: the chore comes round
    let done = feedback.rebuilt(WATCH_CATALOG).await;

    // then: bea alone watches the copy
    assert_eq!(
        feedback
            .watchers()
            .watchers_of(&the_copy())
            .await
            .expect("asking should succeed"),
        [AccountId::from("account_bea")]
    );
    // and: both accounts were walked
    assert_eq!(done, 2);
}
