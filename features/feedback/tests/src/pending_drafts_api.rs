use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::TestServer;
use clock::TickingClock;
use eventsourcing::{Agent, AggregateId, EventStore, Version};
use feedback_contract::{
    AboutDTO, DraftFeedbackRequest, FeedbackDTO, ReadingCopyPlaceDTO, SubmitDraftsRequest,
    VisibilityDTO, refused,
};
use feedback_core::{KIND, ReadingCopyLink};
use readings_contract::MADE;
use serde_json::json;

use crate::support;
use crate::support::NOW;
use crate::wiring;
use crate::wiring::Fed;

const JUST_MADE: &str = "copy_just_made";

/// Begins a comment for the members or for the readers on the whole of a copy.
async fn drafting_on(
    server: &TestServer,
    copy: &str,
    visibility: VisibilityDTO,
) -> axum_test::TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility,
            about: AboutDTO::ReadingCopy {
                reading_copy: copy.to_owned(),
                place: ReadingCopyPlaceDTO::Whole,
            },
            comment: support::saying("Lovely."),
        })
        .await
}

/// A comment begun on the whole of the copy just made.
async fn drafted(server: &TestServer) -> FeedbackDTO {
    let drafted = drafting_on(server, JUST_MADE, VisibilityDTO::Members).await;
    drafted.assert_status(StatusCode::CREATED);

    drafted.json::<FeedbackDTO>()
}

/// The readings telling that the copy just made was made of the loom project, open without end.
async fn heard_made(feedback: &Fed) {
    feedback
        .told(&eventpublishing::published_in_context(
            MADE,
            "reading-copy",
            JUST_MADE,
            1,
            json!({
                "version": 0,
                "name": "MADE",
                "copy_name": "For Lena",
                "extent": { "kind": "work" },
                "open_until": null,
                "deleted_on": null,
            }),
            json!({ "project": "project_loom" }),
            &Agent::System,
            clock::at(NOW),
        ))
        .await;
    feedback.settle().await;
}

/// The drafts of whoever asks on the copy just made, as the list holds them.
async fn drafts_on_it(server: &TestServer) -> Vec<FeedbackDTO> {
    let asked = server
        .get(&format!(
            "/feedback/drafts?subjects=reading_copy:{JUST_MADE}"
        ))
        .await;
    asked.assert_status_ok();

    asked.json::<Vec<FeedbackDTO>>()
}

/// Whether a piece was ever begun, as its events tell.
async fn begun(feedback: &Fed, piece: &str) -> bool {
    !feedback
        .events()
        .read_from(None, &AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed")
        .is_empty()
}

/// Submits the drafts named.
async fn submitting(server: &TestServer, drafts: &[&str]) -> axum_test::TestResponse {
    server
        .post("/feedback/submitted")
        .json(&SubmitDraftsRequest {
            drafts: drafts.iter().map(|draft| (*draft).to_owned()).collect(),
        })
        .await
}

#[tokio::test]
async fn a_draft_on_a_copy_not_heard_of_yet_is_refused_when_submitted_until_the_copy_is_heard_of() {
    // given: ada's draft waiting on a copy not heard of yet
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    let draft = drafted(&ada).await;

    // when: she submits it
    let refused_at_first = submitting(&ada, &[&draft.id]).await;

    // then: it is refused as a copy not heard of yet, to be asked again
    refused_at_first.assert_status(StatusCode::CONFLICT);
    assert_eq!(
        support::refusal(&refused_at_first),
        refused::READING_COPY_UNKNOWN
    );

    // when: bea names it in her submitting
    let by_bea = submitting(&support::as_(&feedback, "account_bea"), &[&draft.id]).await;

    // then: it is passed over, as it is not hers
    by_bea.assert_status_ok();
    assert!(by_bea.json::<Vec<FeedbackDTO>>().is_empty());

    // when: the copy is heard of, and she submits it again
    heard_made(&feedback).await;
    let submitted = submitting(&ada, &[&draft.id]).await;

    // then: it is submitted
    submitted.assert_status_ok();
    let submitted = submitted.json::<Vec<FeedbackDTO>>();
    assert_eq!(
        submitted.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        [&draft.id]
    );
    assert!(!submitted[0].draft);
}

#[tokio::test]
async fn a_draft_on_a_copy_not_heard_of_yet_is_taken_and_becomes_a_draft_once_the_copy_is_heard_of()
{
    // given: ada, an owner of the loom, and a copy the feedback has not heard of yet
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");

    // when: she begins a draft on it
    let draft = drafted(&ada).await;

    // then: it is taken at once, as hers and still a draft
    assert!(draft.draft && draft.by_you);
    assert_eq!(draft.comment, support::saying("Lovely."));

    // when: the copy is heard of
    heard_made(&feedback).await;

    // then: her drafts on it hold the draft, under the id it was taken with
    let drafts = drafts_on_it(&ada).await;
    assert_eq!(
        drafts.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        [&draft.id]
    );
    assert_eq!(drafts[0].comment, support::saying("Lovely."));
}

#[tokio::test]
async fn a_draft_waiting_on_a_copy_it_does_not_fit_is_dropped_once_the_copy_is_heard_of() {
    // given: a comment by zed, who is no member of the loom, and a comment for the readers by bea, who only reads it,
    // both begun on a copy not heard of yet
    let feedback = wiring::a_workbench().await;
    let zed = support::as_(&feedback, "account_zed");
    let bea = support::as_(&feedback, "account_bea");
    let by_zed = drafted(&zed).await;
    let by_bea = drafting_on(&bea, JUST_MADE, VisibilityDTO::Readers).await;
    by_bea.assert_status(StatusCode::CREATED);
    let by_bea = by_bea.json::<FeedbackDTO>();

    // when: the copy is heard of as a copy of the loom
    heard_made(&feedback).await;

    // then: neither became a draft, as zed may not give on it and bea leaves no comments for the readers
    assert!(!begun(&feedback, &by_zed.id).await);
    assert!(!begun(&feedback, &by_bea.id).await);
    assert!(drafts_on_it(&bea).await.is_empty());
}

#[tokio::test]
async fn a_draft_whose_copy_is_not_heard_of_within_an_hour_is_dropped() {
    // given: ada's draft on a copy not heard of yet
    let clock = Arc::new(TickingClock::at(clock::at(NOW)));
    let feedback = wiring::a_workbench_on(clock.clone()).await;
    let ada = support::as_(&feedback, "account_ada");
    let draft = drafted(&ada).await;

    // when: half an hour later the drafts that waited too long are settled
    clock.set(clock::at(NOW + 30 * 60));
    let early = feedback
        .settle_drafts_pending_too_long(100)
        .await
        .expect("settling should succeed");

    // then: hers still waits
    assert_eq!(early, 0);

    // when: more than an hour after she began it, they are settled again
    clock.set(clock::at(NOW + 61 * 60));
    let late = feedback
        .settle_drafts_pending_too_long(100)
        .await
        .expect("settling should succeed");

    // then: hers is dropped, and the copy heard of later holds no draft of hers
    assert_eq!(late, 1);
    heard_made(&feedback).await;
    assert!(!begun(&feedback, &draft.id).await);
    assert!(drafts_on_it(&ada).await.is_empty());
}

#[tokio::test]
async fn a_draft_on_a_copy_heard_of_just_after_it_was_looked_for_becomes_a_draft_at_once() {
    // given: ada, an owner of the loom, and the copy just made heard of
    // just after her draft looked for it and found nothing
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    heard_made(&feedback).await;
    feedback.copies().miss_the_next_lookup();

    // when: she begins a draft on it
    let draft = drafted(&ada).await;

    // then: her drafts on it hold the draft at once, not only once the chore settles it an hour later
    let drafts = drafts_on_it(&ada).await;
    assert_eq!(
        drafts.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        [&draft.id]
    );
}

#[tokio::test]
async fn a_draft_on_a_copy_deleted_or_by_a_guest_on_one_not_heard_of_is_refused() {
    // given: a copy deleted before it was ever heard of
    let feedback = wiring::a_workbench().await;
    feedback
        .forget_reading_copy(None, &ReadingCopyLink::from(JUST_MADE), clock::at(NOW))
        .await
        .expect("forgetting should succeed");

    // when: ada begins a draft on it
    let by_ada = drafting_on(
        &support::as_(&feedback, "account_ada"),
        JUST_MADE,
        VisibilityDTO::Members,
    )
    .await;

    // then: it is refused, as the copy is not known
    by_ada.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&by_ada), refused::READING_COPY_UNKNOWN);

    // when: priya, a guest, begins one on a copy not heard of yet
    let by_priya = drafting_on(
        &support::as_guest(&feedback, "guest_priya"),
        "copy_unheard",
        VisibilityDTO::Members,
    )
    .await;

    // then: it is refused too, as no guest is let in to a copy not heard of
    by_priya.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&by_priya), refused::READING_COPY_UNKNOWN);
}

#[tokio::test]
async fn a_copy_deleted_drops_the_drafts_waiting_on_it() {
    // given: ada's draft waiting on a copy not heard of yet
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    let draft = drafted(&ada).await;

    // when: the copy is deleted, and its making is heard of late
    feedback
        .forget_reading_copy(None, &ReadingCopyLink::from(JUST_MADE), clock::at(NOW))
        .await
        .expect("forgetting should succeed");
    heard_made(&feedback).await;

    // then: her draft was dropped, never begun
    assert!(!begun(&feedback, &draft.id).await);
}
