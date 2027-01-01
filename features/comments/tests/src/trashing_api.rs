use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::TestServer;
use comments_contract::{AboutDTO, CommentDTO, DraftCommentRequest, VisibilityDTO, refused};
use comments_core::{CommentEvent, KIND};
use eventsourcing::{Agent, AggregateId, EventStore, GuestId, Version};
use guests_support::{HearsGuestAccess, Subject};
use time::Duration;

use crate::support;
use crate::support::{NOW, READING_COPY};
use crate::wiring;
use crate::wiring::Fed;

/// One comment given on a passage of the loom copy, seen so.
async fn given_seen_by(server: &TestServer, comment: &str, seen_by: VisibilityDTO) -> CommentDTO {
    let response = server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: seen_by,
            about: support::a_passage(),
            text: support::saying(comment),
        })
        .await;
    response.assert_status(StatusCode::CREATED);
    let response = support::submitting_on(server, READING_COPY).await;
    response.assert_status_ok();

    response.json::<Vec<CommentDTO>>().remove(0)
}

async fn given(server: &TestServer, comment: &str) -> CommentDTO {
    given_seen_by(server, comment, VisibilityDTO::Members).await
}

async fn replied(server: &TestServer, to: &str, comment: &str) -> CommentDTO {
    let response = server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Members,
            about: AboutDTO::Comment {
                comment: to.to_owned(),
            },
            text: support::saying(comment),
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<CommentDTO>()
}

async fn listed_on(server: &TestServer, subject: &str) -> Vec<CommentDTO> {
    server
        .get(&format!("/comments/on?subjects={subject}"))
        .await
        .json::<Vec<CommentDTO>>()
}

fn on_the_copy() -> String {
    format!("reading_copy:{READING_COPY}")
}

/// What the piece's events now hold, if only the snapshot of a piece deleted for good is left.
async fn deleted_for_good(comments: &Fed, piece: &str) -> bool {
    let kept = comments
        .events()
        .read_from(None, &AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed");

    kept.len() == 1
        && matches!(
            &kept[0].event,
            CommentEvent::Snapshotted {
                text: None,
                deleted: true,
                ..
            }
        )
}

async fn due_in_the_trash(comments: &Fed, days: i64) -> Vec<String> {
    comments
        .trash()
        .due(clock::at(NOW) + Duration::days(days), 10)
        .await
        .expect("asking the trash should succeed")
        .into_iter()
        .map(|trashed| trashed.id)
        .collect()
}

#[tokio::test]
async fn a_comment_deleted_goes_into_the_trash_keeping_its_place_while_replies_wait_and_comes_back_restored()
 {
    // given: ada's comment with bea's reply on it
    let comments = wiring::a_workbench().await;
    let (ada, bea) = (
        support::as_(&comments, "account_ada"),
        support::as_(&comments, "account_bea"),
    );
    let adas = given(&ada, "Which boats?").await;
    let beas_reply = replied(&bea, &adas.id, "The fishing boats.").await;

    // when: ada deletes her comment
    ada.delete(&format!("/comments/{}", adas.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it keeps its place on the copy, in the trash, saying nothing and naming nobody
    let listed = listed_on(&bea, &on_the_copy()).await;
    assert_eq!(listed.len(), 1);
    assert!(listed[0].in_the_trash);
    assert!(listed[0].text.is_empty());
    assert_eq!(listed[0].written_by, None);
    // and: bea's reply still reads on it, and nobody replies to it any more
    let on_adas = listed_on(&bea, &format!("comment:{}", adas.id)).await;
    assert_eq!(on_adas.len(), 1);
    assert_eq!(on_adas[0].id, beas_reply.id);
    let replying = bea
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Members,
            about: AboutDTO::Comment {
                comment: adas.id.clone(),
            },
            text: support::saying("Still there?"),
        })
        .await;
    replying.assert_status(StatusCode::NOT_FOUND);
    // and: the trash keeps it for thirty days
    assert_eq!(due_in_the_trash(&comments, 29).await, Vec::<String>::new());
    assert_eq!(due_in_the_trash(&comments, 31).await, [adas.id.as_str()]);

    // when: ada restores it
    ada.post(&format!("/comments/{}/restore", adas.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it reads as she gave it, out of the trash, and the trash keeps it no more
    let listed = listed_on(&bea, &on_the_copy()).await;
    assert!(!listed[0].in_the_trash);
    assert_eq!(listed[0].text, support::saying("Which boats?"));
    assert_eq!(due_in_the_trash(&comments, 31).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_comment_deleted_with_nothing_waiting_on_it_is_listed_and_counted_nowhere() {
    // given: ada's comment and bea's
    let comments = wiring::a_workbench().await;
    let (ada, bea) = (
        support::as_(&comments, "account_ada"),
        support::as_(&comments, "account_bea"),
    );
    let adas = given(&ada, "Which boats?").await;
    let beas = given(&bea, "Too slow.").await;

    // when: ada deletes hers
    ada.delete(&format!("/comments/{}", adas.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: only bea's is listed and counted
    let listed = listed_on(&bea, &on_the_copy()).await;
    assert_eq!(
        listed.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        [&beas.id]
    );
    let counts = bea
        .get(&format!("/comments/counts?subjects={}", on_the_copy()))
        .await
        .json::<Vec<comments_contract::CommentCountDTO>>();
    assert_eq!(counts[0].submitted, 1);
    // and: deleting it again finds nothing
    ada.delete(&format!("/comments/{}", adas.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_comment_left_in_the_trash_past_its_time_is_deleted_for_good_with_its_replies() {
    // given: ada's comment with bea's reply on it, deleted into the trash
    let clock = Arc::new(clock::TickingClock::at(clock::at(NOW)));
    let comments = wiring::a_workbench_on(clock.clone()).await;
    let (ada, bea) = (
        support::as_(&comments, "account_ada"),
        support::as_(&comments, "account_bea"),
    );
    let adas = given(&ada, "Which boats?").await;
    let beas_reply = replied(&bea, &adas.id, "The fishing boats.").await;
    ada.delete(&format!("/comments/{}", adas.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: the trash is purged before its time is over
    comments
        .purging()
        .carry_out()
        .await
        .expect("purging should succeed");

    // then: it still lies there
    assert!(!deleted_for_good(&comments, &adas.id).await);

    // when: thirty-one days pass, and the trash is purged
    clock.set(clock::at(NOW) + Duration::days(31));
    comments
        .purging()
        .carry_out()
        .await
        .expect("purging should succeed");
    comments.settle().await;

    // then: it and its reply are deleted for good, and the trash keeps nothing
    assert!(deleted_for_good(&comments, &adas.id).await);
    assert!(deleted_for_good(&comments, &beas_reply.id).await);
    assert_eq!(due_in_the_trash(&comments, 60).await, Vec::<String>::new());
    assert!(listed_on(&bea, &on_the_copy()).await.is_empty());
}

#[tokio::test]
async fn its_writer_or_an_owner_restores_and_purges_a_comment_and_one_for_its_writer_alone_only_they_do()
 {
    // given: otto's comment and otto's comment for himself alone, both deleted into the trash by otto
    let comments = wiring::a_workbench().await;
    let (ada, otto, hedy) = (
        support::as_(&comments, "account_ada"),
        support::as_(&comments, "account_otto"),
        support::as_(&comments, "account_hedy"),
    );
    let ottos = given(&otto, "Which boats?").await;
    let private = given_seen_by(&otto, "Note to self.", VisibilityDTO::Private).await;
    for piece in [&ottos, &private] {
        otto.delete(&format!("/comments/{}", piece.id))
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }

    // when: hedy, who writes the project, restores otto's comment
    let by_an_author = hedy.post(&format!("/comments/{}/restore", ottos.id)).await;

    // then: it is refused as not hers
    by_an_author.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&by_an_author), refused::NOT_YOURS);

    // when: ada, who owns the project, restores it, and tries to restore and purge otto's note for himself
    ada.post(&format!("/comments/{}/restore", ottos.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    let restoring = ada.post(&format!("/comments/{}/restore", private.id)).await;
    let purging = ada.post(&format!("/comments/{}/purge", private.id)).await;

    // then: the comment is back, and the note is not there for her
    assert!(
        listed_on(&hedy, &on_the_copy())
            .await
            .iter()
            .any(|piece| piece.id == ottos.id && !piece.in_the_trash)
    );
    restoring.assert_status(StatusCode::NOT_FOUND);
    purging.assert_status(StatusCode::NOT_FOUND);
    // and: restoring what is not in the trash finds nothing
    ada.post(&format!("/comments/{}/restore", ottos.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);

    // when: otto purges his note
    otto.post(&format!("/comments/{}/purge", private.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is deleted for good
    assert!(deleted_for_good(&comments, &private.id).await);
}

#[tokio::test]
async fn what_a_guest_deletes_of_their_own_is_deleted_for_good_at_once() {
    // given: priya, a guest of the loom's copy, and her comment given there
    let comments = wiring::a_workbench().await;
    comments
        .let_guest_in(
            None,
            &Agent::Guest(GuestId::from("guest_priya")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    let priya = support::as_guest(&comments, "guest_priya");
    let hers = given(&priya, "This stopped me.").await;

    // when: she deletes it
    priya
        .delete(&format!("/comments/{}", hers.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is deleted for good, and nothing of it lies in the trash
    assert!(deleted_for_good(&comments, &hers.id).await);
    assert_eq!(due_in_the_trash(&comments, 60).await, Vec::<String>::new());
}
