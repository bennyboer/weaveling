use axum::http::StatusCode;
use axum_test::TestServer;
use comments_contract::{
    AboutDTO, COUNTED_AT_ONCE, CommentDTO, DraftCommentRequest, ReadingCopyPlaceDTO,
    RewriteCommentRequest, refused,
};
use live::testing::Subscriber;
use serde_json::json;

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

const THE_LOOM: &str = "project_loom";

async fn submitted_in(server: &TestServer, copy: &str) -> Vec<CommentDTO> {
    let response = support::submitting_on(server, copy).await;
    response.assert_status_ok();

    response.json::<Vec<CommentDTO>>()
}

/// Follows the loom's comments as an account, kept with the server it follows on.
async fn following_the_loom(server: &TestServer) -> Subscriber {
    let mut follower = Subscriber::on(server).await;
    follower
        .subscribe("comments", "comments", &[("project", THE_LOOM)])
        .await;
    follower.following("comments").await;

    follower
}

#[tokio::test]
async fn whoever_may_read_the_project_is_told_of_comments_given_there_as_it_changes_and_goes() {
    // given: bea, a reader, following the loom's comments, and a draft of ada's
    let comments = wiring::a_workbench().await;
    let socket = support::socket_as(&comments, "account_bea");
    let mut bea = following_the_loom(&socket).await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;

    // when: ada submits it
    let given = submitted_in(&ada, READING_COPY).await.remove(0);

    // then: bea is told it changed in the copy, and nothing of what it says
    let frame = bea.frame().await;
    assert_eq!(frame["of"], given.id);
    assert_eq!(
        frame["event"],
        json!({ "kind": "changed", "subject": "reading_copy:copy_loom" })
    );

    // when: ada rewords it, and marks it done
    ada.put(&format!("/comments/{}/text", given.id))
        .json(&RewriteCommentRequest {
            text: support::saying("Which ships?"),
        })
        .await
        .assert_status_ok();
    ada.put(&format!("/comments/{}/done", given.id))
        .await
        .assert_status_ok();

    // then: bea is told it changed, each time
    for _ in 0..2 {
        assert_eq!(bea.frame().await["event"]["kind"], "changed");
    }

    // when: ada deletes it
    ada.delete(&format!("/comments/{}", given.id))
        .await
        .assert_status_no_content();

    // then: bea is told it changed, as it went into the trash
    assert_eq!(bea.frame().await["event"]["kind"], "changed");

    // when: ada purges it from the trash
    ada.post(&format!("/comments/{}/purge", given.id))
        .await
        .assert_status_no_content();

    // then: bea is told it is gone
    let frame = bea.frame().await;
    assert_eq!(frame["of"], given.id);
    assert_eq!(
        frame["event"],
        json!({ "kind": "gone", "subject": "reading_copy:copy_loom" })
    );
}

#[tokio::test]
async fn a_reply_is_told_of_as_given_on_the_comment_it_replies_to() {
    // given: bea following the loom's comments, and ada's comment given there
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let root = submitted_in(&ada, READING_COPY).await.remove(0);
    let socket = support::socket_as(&comments, "account_bea");
    let mut bea = following_the_loom(&socket).await;

    // when: otto replies to it
    let otto = support::as_(&comments, "account_otto");
    let response = otto
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: AboutDTO::Comment {
                comment: root.id.clone(),
            },
            text: support::saying("The fishing boats."),
        })
        .await;
    let reply = response.json::<CommentDTO>();

    // then: bea is told it changed, given on the comment
    let on_the_comment = format!("comment:{}", root.id);
    let frame = bea.frame().await;
    assert_eq!(frame["of"], reply.id);
    assert_eq!(
        frame["event"],
        json!({ "kind": "changed", "subject": on_the_comment })
    );

    // when: otto deletes it for good
    support::deleted_for_good(&otto, &reply.id).await;

    // then: bea is told it changed as it went into the trash, then that it is gone from the comment
    assert_eq!(bea.frame().await["event"]["kind"], "changed");
    let frame = bea.frame().await;
    assert_eq!(frame["of"], reply.id);
    assert_eq!(
        frame["event"],
        json!({ "kind": "gone", "subject": on_the_comment })
    );
}

#[tokio::test]
async fn a_draft_is_never_told_of_while_it_is_written_changed_and_deleted() {
    // given: bea following the loom's comments
    let comments = wiring::a_workbench().await;
    let socket = support::socket_as(&comments, "account_bea");
    let mut bea = following_the_loom(&socket).await;
    let ada = support::as_(&comments, "account_ada");

    // when: ada drafts, rewords and deletes a draft
    let draft = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    ada.put(&format!("/comments/{}/text", draft.id))
        .json(&RewriteCommentRequest {
            text: support::saying("Which ships?"),
        })
        .await
        .assert_status_ok();
    ada.delete(&format!("/comments/{}", draft.id))
        .await
        .assert_status_no_content();

    // then: bea is told nothing
    bea.nothing().await;
}

#[tokio::test]
async fn comments_given_in_another_project_is_not_told() {
    // given: bea following the loom's comments
    let comments = wiring::a_workbench().await;
    let socket = support::socket_as(&comments, "account_bea");
    let mut bea = following_the_loom(&socket).await;

    // when: ada gives comments in the shuttle
    let ada = support::as_(&comments, "account_ada");
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_shuttle".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    submitted_in(&ada, "copy_shuttle").await;

    // then: bea is told nothing
    bea.nothing().await;
}

#[tokio::test]
async fn whoever_may_not_read_the_project_cannot_follow_its_comments_as_if_it_were_not_there() {
    // given: grace, who is no member of the loom
    let comments = wiring::a_workbench().await;
    let socket = support::socket_as(&comments, "account_grace");
    let mut grace = Subscriber::on(&socket).await;

    // when: grace follows the loom's comments
    grace
        .subscribe("comments", "comments", &[("project", THE_LOOM)])
        .await;

    // then: she is told it is not there
    assert_eq!(grace.ended().await, "not-there");
}

async fn pieces(server: &TestServer, ids: &[&str]) -> Vec<CommentDTO> {
    let response = server
        .get(&format!("/comments/pieces?ids={}", ids.join(",")))
        .await;
    response.assert_status_ok();

    response.json::<Vec<CommentDTO>>()
}

#[tokio::test]
async fn the_pieces_heard_of_are_asked_for_by_their_ids_in_the_order_asked() {
    // given: two pieces ada gave in the loom
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(&ada, support::a_passage(), support::saying("Lovely.")).await;
    let given = submitted_in(&ada, READING_COPY).await;
    let (boats, lovely) = (&given[0].id, &given[1].id);

    // when: bea asks for them, the later first
    let bea = support::as_(&comments, "account_bea");
    let found = pieces(&bea, &[lovely, boats]).await;

    // then: she finds both, in the order asked, as ada's
    let ids: Vec<&str> = found.iter().map(|piece| piece.id.as_str()).collect();
    assert_eq!(ids, vec![lovely.as_str(), boats.as_str()]);
    assert!(found.iter().all(|piece| !piece.by_you));
    assert_eq!(found[0].written_by.as_deref(), Some("Ada"));
}

#[tokio::test]
async fn a_piece_not_there_for_the_asker_is_left_out_of_the_pieces_asked_for() {
    // given: a piece ada gave in the loom, her draft there, and a piece she gave in the shuttle, which bea may not read
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let given = submitted_in(&ada, READING_COPY).await.remove(0);
    let draft = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_shuttle".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    let elsewhere = submitted_in(&ada, "copy_shuttle").await.remove(0);

    // when: bea asks for all of them, and for a piece that never was
    let bea = support::as_(&comments, "account_bea");
    let found = pieces(&bea, &[&draft.id, "not-a-piece", &elsewhere.id, &given.id]).await;

    // then: she finds only the piece given where she may read
    let ids: Vec<&str> = found.iter().map(|piece| piece.id.as_str()).collect();
    assert_eq!(ids, vec![given.id.as_str()]);
}

#[tokio::test]
async fn more_pieces_than_are_counted_at_once_are_refused() {
    // given: more ids than are counted at once
    let comments = wiring::a_workbench().await;
    let bea = support::as_(&comments, "account_bea");
    let ids: Vec<String> = (0..=COUNTED_AT_ONCE)
        .map(|n| format!("piece_{n}"))
        .collect();

    // when: they are asked for together
    let response = bea
        .get(&format!("/comments/pieces?ids={}", ids.join(",")))
        .await;

    // then: it is refused
    response.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&response), refused::TOO_MANY_COUNTED);
}
