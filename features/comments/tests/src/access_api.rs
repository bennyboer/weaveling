use axum::http::StatusCode;
use axum_test::TestServer;
use comments_contract::{AboutDTO, CommentDTO, DraftCommentRequest, ReadingCopyPlaceDTO, refused};

use comments_core::{CommentEvent, KIND, ReadingCopyLink};
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, Version};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

/// One's drafts in the loom copy, submitted together.
async fn given(server: &TestServer) -> Vec<CommentDTO> {
    let response = support::submitting_on(server, READING_COPY).await;
    response.assert_status_ok();

    response.json::<Vec<CommentDTO>>()
}

#[tokio::test]
async fn to_someone_who_is_no_member_the_comments_on_a_project_is_not_there() {
    // given: ada's comments given in the loom project, and zed, who is no member of it
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let zed = support::as_(&comments, "account_zed");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&ada).await.remove(0);

    // expect: the project's comments, its copy's, its givers, its counts and what is pending are not there for zed
    for asked in [
        "/comments/on?project=project_loom".to_owned(),
        format!("/comments/on?subjects=reading_copy:{READING_COPY}"),
        format!("/comments/drafts?subjects=reading_copy:{READING_COPY}"),
        "/comments/givers?project=project_loom".to_owned(),
        format!("/comments/counts?subjects=reading_copy:{READING_COPY}"),
        "/comments/pending?project=project_loom".to_owned(),
    ] {
        zed.get(&asked).await.assert_status(StatusCode::NOT_FOUND);
    }
    // and: zed may neither draft in the copy nor mark ada's comments done
    zed.post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            text: support::saying("Me too."),
        })
        .await
        .assert_status(StatusCode::NOT_FOUND);
    zed.put(&format!("/comments/{}/done", boats.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_reader_gives_comments_and_the_authors_mark_it_done() {
    // given: bea, who reads the loom project, giving comments in it
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    let otto = support::as_(&comments, "account_otto");
    support::drafted(&bea, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&bea).await.remove(0);

    // when: bea marks it done
    let by_a_reader = bea.put(&format!("/comments/{}/done", boats.id)).await;

    // then: it is refused, as only the authors and owners work comments through
    by_a_reader.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&by_a_reader), refused::MARKED_BY_AUTHORS);

    // when: otto, who writes the project, marks it done
    let by_an_author = otto.put(&format!("/comments/{}/done", boats.id)).await;

    // then: it is done
    by_an_author.assert_status_ok();
    assert!(by_an_author.json::<CommentDTO>().done);
}

#[tokio::test]
async fn an_owner_deletes_the_comments_given_by_anyone_but_an_author_does_not() {
    // given: bea's comments given, and bea's draft
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    let otto = support::as_(&comments, "account_otto");
    support::drafted(&bea, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&bea).await.remove(0);
    let draft = support::drafted(
        &bea,
        AboutDTO::ReadingCopy {
            reading_copy: READING_COPY.to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Still thinking."),
    )
    .await;

    // when: otto, who writes the project but does not own it, deletes the comments given
    let by_an_author = otto.delete(&format!("/comments/{}", boats.id)).await;

    // then: it is refused as not theirs
    by_an_author.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&by_an_author), refused::NOT_YOURS);

    // when: ada, who owns the project, deletes it
    ada.delete(&format!("/comments/{}", boats.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is gone for everyone
    let left = bea.get("/comments/on?project=project_loom").await;
    assert!(left.json::<Vec<CommentDTO>>().is_empty());
    // and: bea's draft is not there for ada to delete
    ada.delete(&format!("/comments/{}", draft.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn comments_asked_for_in_no_project_and_on_no_copy_is_refused() {
    // given: ada
    let ada = support::as_(&wiring::a_workbench().await, "account_ada");

    // when: comments are asked for on a scene alone, which may lie in any project
    let response = ada.get("/comments/on?places=scene:scene_harbour").await;

    // then: it is refused as no place named that tells whose it is
    response.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&response), refused::PLACE_UNNAMED);
}

#[tokio::test]
async fn a_piece_deleted_leaves_no_word_of_it_behind() {
    // given: ada's comments given on a passage
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&ada).await.remove(0);

    // when: ada deletes it for good
    support::deleted_for_good(&ada, &boats.id).await;

    // then: its events collapsed into one snapshot, which holds neither the passage nor the comment
    let kept = events
        .read_from(
            None,
            &AggregateId::from(boats.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    assert_eq!(
        kept.len(),
        1,
        "only the snapshot of the deleted piece stays"
    );
    match &kept[0].event {
        CommentEvent::Snapshotted {
            about,
            text: comment,
            deleted,
            ..
        } => {
            assert_eq!((about, comment), (&None, &None));
            assert!(deleted);
        }
        other => panic!("a snapshot was expected, not {other:?}"),
    }
}

#[tokio::test]
async fn a_deleted_reading_copy_takes_its_comments_with_it_drafts_and_all() {
    // given: in the loom copy comments given by ada and bea's draft, and in the weft copy ada's comments
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&ada).await.remove(0);
    let draft = support::drafted(
        &bea,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_weft".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    support::submitting_on(&ada, "copy_weft")
        .await
        .assert_status_ok();

    // when: the loom copy is swept, as its deletion asks
    comments
        .sweep_reading_copy(&ReadingCopyLink::from(READING_COPY))
        .await
        .expect("sweeping should succeed");

    // then: nothing is left of the loom copy's comments, nor of the draft
    let left = ada.get("/comments/on?project=project_loom").await;
    let left: Vec<String> = left
        .json::<Vec<CommentDTO>>()
        .into_iter()
        .filter_map(|piece| match piece.about {
            AboutDTO::ReadingCopy { reading_copy, .. } => Some(reading_copy),
            AboutDTO::Comment { .. } | AboutDTO::LiveWork { .. } => None,
        })
        .collect();
    assert_eq!(left, ["copy_weft"]);
    assert!(
        bea.get(&format!(
            "/comments/drafts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<CommentDTO>>()
        .is_empty()
    );
    // and: no word of either is kept
    for piece in [&boats.id, &draft.id] {
        let kept = events
            .read_from(
                None,
                &AggregateId::from(piece.as_str()),
                KIND,
                Version::ZERO,
            )
            .await
            .expect("reading the stream should succeed");
        assert_eq!(
            kept.len(),
            1,
            "only the snapshot of the deleted piece stays"
        );
    }
    // and: sweeping again finds nothing more to do
    comments
        .sweep_reading_copy(&ReadingCopyLink::from(READING_COPY))
        .await
        .expect("sweeping again should succeed");
}

#[tokio::test]
async fn a_reply_heard_of_only_once_its_comment_was_deleted_is_erased_all_the_same() {
    // given: ada's comments given on a passage
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let boats = given(&ada).await.remove(0);
    // and: bea's reply to it, written but not yet in the catalog
    let reply = support::unsettled_as(&comments, "account_bea")
        .post("/comments")
        .json(&comments_contract::DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: AboutDTO::Comment {
                comment: boats.id.clone(),
            },
            text: support::saying("The fishing boats."),
        })
        .await
        .json::<CommentDTO>();

    // when: ada deletes the comment for good before the reply reaches the catalog, and what was published then settles
    let ada = Agent::Account(AccountId::from("account_ada"));
    comments
        .delete(&boats.id, &ada)
        .await
        .expect("deleting should succeed");
    comments
        .purge_now(&boats.id, &ada)
        .await
        .expect("purging should succeed");
    comments.settle().await;

    // then: the reply is erased too, no word of it kept
    let kept = events
        .read_from(
            None,
            &AggregateId::from(reply.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    assert_eq!(kept.len(), 1, "only the snapshot of the erased reply stays");
    assert!(matches!(
        &kept[0].event,
        CommentEvent::Snapshotted {
            text: None,
            deleted: true,
            ..
        }
    ));
}
