use std::str::FromStr;
use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::TestServer;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, Version};
use feedback_contract::{AboutDTO, DraftFeedbackRequest, FeedbackDTO};
use feedback_core::{Catalogued, FeedbackEvent, FeedbackId, KIND};
use feedback_messaging::RememberAccountNamesListener;
use inbox::{InMemoryInbox, Inboxed};
use messaging::{InMemoryDeliveries, InProcessDispatcher, Listener, Message, RoutingKey};
use outbox::{InMemoryOutbox, Outbox};
use serde_json::json;
use transactions::InMemoryTransactions;

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;
use crate::wiring::Fed;

fn ada() -> Agent {
    Agent::Account(AccountId::from("account_ada"))
}

/// One comment given on a passage of the loom copy.
async fn given(server: &TestServer, comment: &str) -> FeedbackDTO {
    support::drafted(server, support::a_passage(), support::saying(comment)).await;
    let response = support::submitting_on(server, READING_COPY).await;
    response.assert_status_ok();

    response.json::<Vec<FeedbackDTO>>().remove(0)
}

async fn replied(server: &TestServer, to: &str, comment: &str) -> FeedbackDTO {
    let response = server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: AboutDTO::Feedback {
                feedback: to.to_owned(),
            },
            comment: support::saying(comment),
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<FeedbackDTO>()
}

async fn listed_on(server: &TestServer, subject: &str) -> Vec<FeedbackDTO> {
    server
        .get(&format!("/feedback/on?subjects={subject}"))
        .await
        .json::<Vec<FeedbackDTO>>()
}

fn found<'a>(listed: &'a [FeedbackDTO], piece: &FeedbackDTO) -> &'a FeedbackDTO {
    listed
        .iter()
        .find(|each| each.id == piece.id)
        .expect("the piece should be listed")
}

#[tokio::test]
async fn what_a_writer_erased_keeps_its_place_saying_nothing_and_naming_nobody_and_the_replies_on_it_stay()
 {
    // given: ada's comment and bea's reply on it, bea's comment and ada's reply on that
    let feedback = wiring::a_workbench().await;
    let (ada_s, bea_s) = (
        support::as_(&feedback, "account_ada"),
        support::as_(&feedback, "account_bea"),
    );
    let adas = given(&ada_s, "Which boats?").await;
    let beas_reply = replied(&bea_s, &adas.id, "The fishing boats.").await;
    let beas = given(&bea_s, "Too slow.").await;
    let adas_reply = replied(&ada_s, &beas.id, "Agreed.").await;

    // when: ada leaves, asking for her comments to go
    feedback
        .erase_comments_of(&ada())
        .await
        .expect("erasing should succeed");

    // then: her comment is still given on the copy, saying nothing and naming nobody
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    let erased = found(&on_the_copy, &adas);
    assert!(erased.erased);
    assert!(erased.comment.is_empty());
    assert_eq!(erased.written_by, None);
    assert!(!erased.by_a_guest);
    assert_eq!(erased.about, adas.about);
    // and: bea's comment stands as she gave it
    let kept = found(&on_the_copy, &beas);
    assert!(!kept.erased);
    assert_eq!(kept.comment, support::saying("Too slow."));
    // and: bea's reply on ada's comment still reads
    let on_adas = listed_on(&bea_s, &format!("feedback:{}", adas.id)).await;
    assert_eq!(on_adas.len(), 1);
    assert_eq!(
        found(&on_adas, &beas_reply).comment,
        support::saying("The fishing boats.")
    );
    // and: ada's reply on bea's comment stays in its thread, erased too
    let on_beas = listed_on(&bea_s, &format!("feedback:{}", beas.id)).await;
    let erased_reply = found(&on_beas, &adas_reply);
    assert!(erased_reply.erased);
    assert!(erased_reply.comment.is_empty());
    assert_eq!(erased_reply.written_by, None);
}

#[tokio::test]
async fn what_was_erased_leaves_no_word_of_it_nor_its_writer_in_its_events() {
    // given: ada's comment given on a passage
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    let ada_s = support::as_(&feedback, "account_ada");
    let adas = given(&ada_s, "Which boats?").await;

    // when: ada's comments are erased
    feedback
        .erase_comments_of(&ada())
        .await
        .expect("erasing should succeed");

    // then: its events collapsed into one snapshot, keeping its place without its words or its writer
    let kept = events
        .read_from(
            None,
            &AggregateId::from(adas.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    assert_eq!(kept.len(), 1, "only the snapshot of the erased piece stays");
    assert_eq!(kept[0].metadata.agent, Agent::System);
    match &kept[0].event {
        FeedbackEvent::Snapshotted {
            about,
            comment,
            written_by,
            erased,
            deleted,
            ..
        } => {
            assert!(about.is_some());
            assert_eq!(comment, &None);
            assert_eq!(written_by, &Agent::System);
            assert!(*erased);
            assert!(!*deleted);
        }
        other => panic!("a snapshot was expected, not {other:?}"),
    }
}

#[tokio::test]
async fn erasing_again_changes_nothing_and_leaves_drafts_to_be_dropped_apart() {
    // given: ada's comment given, and her draft
    let feedback = wiring::a_workbench().await;
    let ada_s = support::as_(&feedback, "account_ada");
    let adas = given(&ada_s, "Which boats?").await;
    let draft = support::drafted(
        &ada_s,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;

    // when: ada's comments are erased twice
    for _ in 0..2 {
        feedback
            .erase_comments_of(&ada())
            .await
            .expect("erasing should succeed");
    }

    // then: her comment is erased once and for all
    let bea_s = support::as_(&feedback, "account_bea");
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    assert!(found(&on_the_copy, &adas).erased);
    // and: her draft is still hers, as drafts are dropped rather than erased
    let drafts = ada_s
        .get(&format!(
            "/feedback/drafts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].id, draft.id);
    assert_eq!(drafts[0].comment, support::saying("Still thinking."));
}

/// `account.deleted` for ada, saying whether her comments are to be deleted too.
fn ada_deleted(delete_comments: bool) -> Message {
    Message::opening(
        RoutingKey::parse(accounts_contract::DELETED).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": "DELETED", "delete_comments": delete_comments },
            "aggregate": { "id": "account_ada", "kind": "account", "version": 9 },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": {},
        }),
        clock::at(1_700_000_000),
    )
}

/// The feedback hearing ada's account deleted, as its listener of account names does, and settling after.
async fn hears_ada_deleted(feedback: &Fed, delete_comments: bool) {
    takes_in_ada_deleted(feedback, feedback.outbox(), delete_comments).await;
    feedback.settle().await;
}

/// An outbox nothing is ever delivered from, so what a listener asks next never happens.
fn nowhere() -> Arc<dyn Outbox> {
    let clock = Arc::new(clock::FixedClock::new(clock::at(0)));
    let dispatcher = InProcessDispatcher::queueing_to(Arc::new(InMemoryDeliveries::new()));

    Arc::new(InMemoryOutbox::new(Arc::new(dispatcher), clock))
}

/// The feedback taking in ada's account deleted, as its listener of account names does,
/// asking what comes next through the outbox given.
async fn takes_in_ada_deleted(feedback: &Fed, outbox: Arc<dyn Outbox>, delete_comments: bool) {
    let listener = Inboxed::new(
        RememberAccountNamesListener::new(
            (**feedback).clone(),
            outbox,
            Arc::new(clock::FixedClock::new(clock::at(1_700_000_000))),
        ),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(0),
        )))),
    );
    listener
        .handle(&ada_deleted(delete_comments))
        .await
        .expect("an account deleted is taken in");
}

/// Ada's comment submitted on a passage of the loom copy, not yet in the catalog.
async fn submitted_unsettled(feedback: &Fed) -> FeedbackDTO {
    support::drafted(
        &support::as_(feedback, "account_ada"),
        support::a_passage(),
        support::saying("Which boats?"),
    )
    .await;
    let response = support::submitting_on(
        &support::unsettled_as(feedback, "account_ada"),
        READING_COPY,
    )
    .await;
    response.assert_status_ok();

    response.json::<Vec<FeedbackDTO>>().remove(0)
}

#[tokio::test]
async fn an_account_deleted_asking_for_its_comments_to_go_finds_them_erased_and_the_replies_on_them_stay()
 {
    // given: ada's comment, and bea's reply on it
    let feedback = wiring::a_workbench().await;
    let (ada_s, bea_s) = (
        support::as_(&feedback, "account_ada"),
        support::as_(&feedback, "account_bea"),
    );
    let adas = given(&ada_s, "Which boats?").await;
    let beas_reply = replied(&bea_s, &adas.id, "The fishing boats.").await;

    // when: ada's account is deleted, her comments asked to go with it
    hears_ada_deleted(&feedback, true).await;

    // then: her comment keeps its place, saying nothing and naming nobody
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    let erased = found(&on_the_copy, &adas);
    assert!(erased.erased);
    assert!(erased.comment.is_empty());
    assert_eq!(erased.written_by, None);
    // and: bea's reply on it still reads
    let on_adas = listed_on(&bea_s, &format!("feedback:{}", adas.id)).await;
    assert_eq!(
        found(&on_adas, &beas_reply).comment,
        support::saying("The fishing boats.")
    );
}

#[tokio::test]
async fn an_account_deleted_keeping_its_comments_leaves_them_saying_what_they_said_naming_nobody() {
    // given: ada's comment
    let feedback = wiring::a_workbench().await;
    let adas = given(&support::as_(&feedback, "account_ada"), "Which boats?").await;

    // when: ada's account is deleted, her comments kept
    hears_ada_deleted(&feedback, false).await;

    // then: her comment still says what it said, naming nobody
    let bea_s = support::as_(&feedback, "account_bea");
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    let kept = found(&on_the_copy, &adas);
    assert!(!kept.erased);
    assert_eq!(kept.comment, support::saying("Which boats?"));
    assert_eq!(kept.written_by, None);
}

#[tokio::test]
async fn a_comment_heard_of_only_after_its_deleted_writers_comments_were_erased_is_erased_all_the_same()
 {
    // given: ada's comment submitted, not yet in the catalog
    let feedback = wiring::a_workbench().await;
    let adas = submitted_unsettled(&feedback).await;
    // and: her account deleted asking for her comments to go, and the sweep done before the comment reached the catalog
    takes_in_ada_deleted(&feedback, nowhere(), true).await;
    feedback
        .erase_comments_of(&ada())
        .await
        .expect("erasing should succeed");

    // when: the comment reaches the catalog
    let piece = FeedbackId::from_str(&adas.id).expect("a piece's id");
    let catalogued = feedback
        .catalogue(None, &piece)
        .await
        .expect("cataloguing should succeed");

    // then: it is found to be settled, and listed with none of its words meanwhile
    assert_eq!(catalogued, Catalogued::LeftByWriterGone);
    let unsettled_bea = support::unsettled_as(&feedback, "account_bea");
    let meanwhile = listed_on(&unsettled_bea, &format!("reading_copy:{READING_COPY}")).await;
    assert!(meanwhile.iter().all(|each| each.id != adas.id));
    // and: once what was published settles, it keeps its place, saying nothing and naming nobody
    feedback.settle().await;
    let bea_s = support::as_(&feedback, "account_bea");
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    let erased = found(&on_the_copy, &adas);
    assert!(erased.erased);
    assert!(erased.comment.is_empty());
    assert_eq!(erased.written_by, None);
}

#[tokio::test]
async fn a_draft_heard_of_only_after_its_deleted_writers_drafts_were_dropped_is_dropped_all_the_same()
 {
    // given: ada's draft, not yet in the catalog
    let feedback = wiring::a_workbench().await;
    let draft = support::drafted(
        &support::unsettled_as(&feedback, "account_ada"),
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    // and: her account deleted keeping her comments, and her drafts dropped before the draft reached the catalog
    takes_in_ada_deleted(&feedback, nowhere(), false).await;
    feedback
        .drop_drafts_of(&AccountId::from("account_ada"))
        .await
        .expect("dropping should succeed");

    // when: what was published settles
    feedback.settle().await;

    // then: the draft is deleted, no word of it kept
    let kept = feedback
        .events()
        .read_from(
            None,
            &AggregateId::from(draft.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    assert_eq!(
        kept.len(),
        1,
        "only the snapshot of the dropped draft stays"
    );
    assert!(matches!(
        &kept[0].event,
        FeedbackEvent::Snapshotted {
            comment: None,
            deleted: true,
            ..
        }
    ));
}

#[tokio::test]
async fn a_comment_heard_of_only_after_its_writer_was_deleted_keeping_their_comments_says_what_it_said()
 {
    // given: ada's comment submitted, not yet in the catalog
    let feedback = wiring::a_workbench().await;
    let adas = submitted_unsettled(&feedback).await;
    // and: her account deleted, her comments kept
    takes_in_ada_deleted(&feedback, nowhere(), false).await;

    // when: what was published settles
    feedback.settle().await;

    // then: her comment still says what it said, naming nobody
    let bea_s = support::as_(&feedback, "account_bea");
    let on_the_copy = listed_on(&bea_s, &format!("reading_copy:{READING_COPY}")).await;
    let kept = found(&on_the_copy, &adas);
    assert!(!kept.erased);
    assert_eq!(kept.comment, support::saying("Which boats?"));
    assert_eq!(kept.written_by, None);
}
