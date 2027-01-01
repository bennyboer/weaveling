use axum::http::StatusCode;
use comments_contract::{
    AboutDTO, CommentCountDTO, CommentDTO, DraftCommentRequest, PendingDTO, VisibilityDTO, refused,
};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

async fn drafted_for_themselves(
    server: &axum_test::TestServer,
    about: AboutDTO,
    said: &str,
) -> axum_test::TestResponse {
    server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Private,
            about,
            text: support::saying(said),
        })
        .await
}

fn ids(found: Vec<CommentDTO>) -> Vec<String> {
    found.into_iter().map(|piece| piece.id).collect()
}

#[tokio::test]
async fn a_comment_for_its_writer_alone_is_found_counted_and_pending_for_them_and_nobody_else() {
    // given: otto's comment for himself alone and ada's comment for the members, both submitted on the copy
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let own = drafted_for_themselves(&otto, support::a_passage(), "Check the tides.").await;
    own.assert_status(StatusCode::CREATED);
    let own = own.json::<CommentDTO>();
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    let for_members = support::drafted(&ada, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    let on_the_copy = format!("/comments/on?subjects=reading_copy:{READING_COPY}");
    let counted = async |server: &axum_test::TestServer| {
        let counted = server
            .get(&format!(
                "/comments/counts?subjects=reading_copy:{READING_COPY}"
            ))
            .await
            .json::<Vec<CommentCountDTO>>();
        (counted[0].submitted, counted[0].not_done)
    };
    let pending = async |server: &axum_test::TestServer| {
        server
            .get("/comments/pending?project=project_loom")
            .await
            .json::<PendingDTO>()
            .total
    };

    // when: each reads the comments on the copy
    let by_otto = otto.get(&on_the_copy).await.json::<Vec<CommentDTO>>();
    let by_ada = ada.get(&on_the_copy).await.json::<Vec<CommentDTO>>();

    // then: ada finds only her own
    assert_eq!(ids(by_ada), std::slice::from_ref(&for_members.id));
    // and: otto finds his own, kept for him alone, beside ada's
    assert_eq!(own.visibility, VisibilityDTO::Private);
    assert_eq!(ids(by_otto), [own.id.clone(), for_members.id]);
    // and: it is counted as given and pending for otto alone
    assert_eq!(counted(&otto).await, (2, 2));
    assert_eq!(counted(&ada).await, (1, 1));
    assert_eq!(pending(&otto).await, 2);
    assert_eq!(pending(&ada).await, 1);
    // and: asked for by its id, ada does not find it
    let by_id = format!("/comments/pieces?ids={}", own.id);
    assert_eq!(
        ids(otto.get(&by_id).await.json()),
        std::slice::from_ref(&own.id)
    );
    assert!(ids(ada.get(&by_id).await.json()).is_empty());
    // and: asked for as seen only by its writer, otto finds it and ada nothing
    let only_me = format!("{on_the_copy}&seen_by=private");
    assert_eq!(ids(otto.get(&only_me).await.json()), [own.id]);
    assert!(ids(ada.get(&only_me).await.json()).is_empty());
}

#[tokio::test]
async fn a_comment_for_its_writer_alone_is_replied_to_by_them_alone_their_replies_kept_as_theirs() {
    // given: otto's comment for himself alone, submitted on the copy
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let own = drafted_for_themselves(&otto, support::a_passage(), "Check the tides.")
        .await
        .json::<CommentDTO>();
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    let replying = |said: &str| DraftCommentRequest {
        visibility: VisibilityDTO::Members,
        about: AboutDTO::Comment {
            comment: own.id.clone(),
        },
        text: support::saying(said),
    };

    // when: otto replies to it, and ada tries to
    let his = otto
        .post("/comments")
        .json(&replying("Done, high tide."))
        .await;
    let hers = ada.post("/comments").json(&replying("What tides?")).await;

    // then: his reply is kept for him alone
    his.assert_status(StatusCode::CREATED);
    let his = his.json::<CommentDTO>();
    assert_eq!(his.visibility, VisibilityDTO::Private);
    // and: hers is refused, as the comment is not there for her
    hers.assert_status(StatusCode::NOT_FOUND);
    // and: the thread holds his reply for him, and nothing for her
    let thread = format!("/comments/on?subjects=comment:{}", own.id);
    assert_eq!(ids(otto.get(&thread).await.json()), [his.id]);
    assert!(ids(ada.get(&thread).await.json()).is_empty());
}

#[tokio::test]
async fn a_guest_keeps_no_comment_for_themselves_alone() {
    // given: priya, a guest reading the loom's copy
    let comments = crate::for_the_readers_api::priya_reading().await;
    let priya = support::as_guest(&comments, "guest_priya");

    // when: she drafts a comment for herself alone
    let drafted = drafted_for_themselves(&priya, support::a_passage(), "Mine.").await;

    // then: it is refused, as a guest's comments are always seen by the members
    drafted.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&drafted), refused::ONLY_ME_BY_MEMBERS);
}
