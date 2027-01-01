use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use comments_contract::{
    AboutDTO, ChangeVisibilityRequest, CommentBlockDTO, CommentDTO, CommentRunDTO,
    DraftCommentRequest, MentionedDTO, VisibilityDTO, refused,
};
use comments_core::{CommentEvent, KIND, MentionedReader};
use eventsourcing::{AccountId, AggregateId, EventStore, Version};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

async fn changed(server: &TestServer, piece: &str, visibility: VisibilityDTO) -> TestResponse {
    server
        .put(&format!("/comments/{piece}/visibility"))
        .json(&ChangeVisibilityRequest { visibility })
        .await
}

async fn given(
    server: &TestServer,
    visibility: VisibilityDTO,
    text: Vec<CommentBlockDTO>,
) -> CommentDTO {
    let drafted = server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility,
            about: support::a_passage(),
            text,
        })
        .await;
    drafted.assert_status(StatusCode::CREATED);
    support::submitting_on(server, READING_COPY)
        .await
        .assert_status_ok();

    drafted.json::<CommentDTO>()
}

async fn replied(server: &TestServer, to: &str, said: &str) -> TestResponse {
    server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Members,
            about: AboutDTO::Comment {
                comment: to.to_owned(),
            },
            text: support::saying(said),
        })
        .await
}

fn mentioning_ada() -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![
            CommentRunDTO::Mention {
                who: MentionedDTO::Account {
                    account: "account_ada".to_owned(),
                },
                name: None,
                in_project: false,
            },
            CommentRunDTO::Text {
                text: " check the tides.".to_owned(),
                emphasis: false,
                strong: false,
                link: None,
            },
        ],
    }]
}

fn ids(found: Vec<CommentDTO>) -> Vec<String> {
    found.into_iter().map(|piece| piece.id).collect()
}

fn on_the_copy() -> String {
    format!("/comments/on?subjects=reading_copy:{READING_COPY}")
}

#[tokio::test]
async fn its_writer_changes_who_sees_a_comment_either_way_while_nobody_else_replied() {
    // given: otto's comment for the members, given on the copy
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let comment = given(&otto, VisibilityDTO::Members, support::saying("Slow.")).await;

    // when: he narrows it to himself alone
    let narrowed = changed(&otto, &comment.id, VisibilityDTO::Private).await;

    // then: it is seen by him alone, and ada no longer finds it
    narrowed.assert_status_ok();
    assert_eq!(
        narrowed.json::<CommentDTO>().visibility,
        VisibilityDTO::Private
    );
    comments.settle().await;
    assert!(ids(ada.get(&on_the_copy()).await.json()).is_empty());

    // when: he widens it to the readers
    let widened = changed(&otto, &comment.id, VisibilityDTO::Readers).await;

    // then: it is seen by the readers, and ada finds it again
    widened.assert_status_ok();
    assert_eq!(
        widened.json::<CommentDTO>().visibility,
        VisibilityDTO::Readers
    );
    comments.settle().await;
    assert_eq!(ids(ada.get(&on_the_copy()).await.json()), [comment.id]);
}

#[tokio::test]
async fn once_someone_else_replied_who_sees_a_comment_stays_as_it_is() {
    // given: otto's comment given on the copy, and ada's reply to it
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let comment = given(&otto, VisibilityDTO::Members, support::saying("Slow.")).await;
    replied(&ada, &comment.id, "Agreed.")
        .await
        .assert_status(StatusCode::CREATED);
    comments.settle().await;

    // when: otto narrows it to himself alone
    let narrowed = changed(&otto, &comment.id, VisibilityDTO::Private).await;

    // then: it is refused, as ada replied
    narrowed.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&narrowed), refused::REPLIED_TO_BY_OTHERS);
    // and: the comment is listed as replied to by others
    let listed = otto.get(&on_the_copy()).await.json::<Vec<CommentDTO>>();
    assert!(listed[0].replied_to_by_others);
}

#[tokio::test]
async fn a_comment_only_its_writer_replied_to_is_listed_as_replied_to_by_nobody_else() {
    // given: otto's comment given on the copy, and his own reply to it
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let comment = given(&otto, VisibilityDTO::Members, support::saying("Slow.")).await;
    replied(&otto, &comment.id, "Or not.")
        .await
        .assert_status(StatusCode::CREATED);
    comments.settle().await;

    // when: the comments on the copy are listed
    let listed = otto.get(&on_the_copy()).await.json::<Vec<CommentDTO>>();

    // then: it has a reply, and nobody else replied
    assert_eq!(listed[0].replies, 1);
    assert!(!listed[0].replied_to_by_others);
}

#[tokio::test]
async fn a_comment_widened_from_its_writer_alone_takes_their_replies_along_and_tells_whoever_it_mentions()
 {
    // given: otto's comment for himself alone mentioning ada, and his own reply to it
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let own = given(&otto, VisibilityDTO::Private, mentioning_ada()).await;
    let reply = replied(&otto, &own.id, "High tide at six.").await;
    reply.assert_status(StatusCode::CREATED);
    let reply = reply.json::<CommentDTO>();
    comments.settle().await;

    // when: he widens it to the members
    changed(&otto, &own.id, VisibilityDTO::Members)
        .await
        .assert_status_ok();
    comments.settle().await;

    // then: ada finds the comment and his reply in its thread
    assert_eq!(
        ids(ada.get(&on_the_copy()).await.json()),
        std::slice::from_ref(&own.id)
    );
    let thread = format!("/comments/on?subjects=comment:{}", own.id);
    assert_eq!(ids(ada.get(&thread).await.json()), [reply.id]);
    // and: ada is told she is mentioned, as if it were new
    let told: Vec<Vec<MentionedReader>> = events
        .read_from(
            None,
            &AggregateId::from(own.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .filter_map(|recorded| match recorded.event {
            CommentEvent::Mentioned { readers, .. } => Some(readers),
            _ => None,
        })
        .collect();
    assert_eq!(
        told,
        [vec![MentionedReader::Account(AccountId::from(
            "account_ada"
        ))]]
    );
}

#[tokio::test]
async fn only_its_writer_changes_who_sees_a_comment_as_they_may_write_never_a_reply_alone() {
    // given: otto's comment with his own reply, and bea's comment, a reader of the loom
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    let comment = given(&otto, VisibilityDTO::Members, support::saying("Slow.")).await;
    let reply = replied(&otto, &comment.id, "Or not.")
        .await
        .json::<CommentDTO>();
    let beas = given(&bea, VisibilityDTO::Members, support::saying("Lovely.")).await;
    comments.settle().await;

    // when: ada changes otto's, otto changes his reply alone, and bea widens hers to the readers
    let by_ada = changed(&ada, &comment.id, VisibilityDTO::Private).await;
    let a_reply = changed(&otto, &reply.id, VisibilityDTO::Private).await;
    let by_bea = changed(&bea, &beas.id, VisibilityDTO::Readers).await;

    // then: ada's is refused, as it is not hers
    by_ada.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&by_ada), refused::NOT_YOURS);
    // and: the reply changes only with its comment
    a_reply.assert_status(StatusCode::CONFLICT);
    assert_eq!(
        support::refusal(&a_reply),
        refused::REPLY_FOLLOWS_ITS_THREAD
    );
    // and: bea may not write for the readers
    by_bea.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        support::refusal(&by_bea),
        refused::FOR_THE_READERS_BY_AUTHORS
    );
}

#[tokio::test]
async fn a_guest_never_changes_who_sees_their_comment() {
    // given: priya, a guest reading the loom's copy, and her comment given there
    let comments = crate::for_the_readers_api::priya_reading().await;
    let priya = support::as_guest(&comments, "guest_priya");
    let hers = given(&priya, VisibilityDTO::Members, support::saying("Mine.")).await;

    // when: she narrows it to herself alone, and widens it to the readers
    let narrowed = changed(&priya, &hers.id, VisibilityDTO::Private).await;
    let widened = changed(&priya, &hers.id, VisibilityDTO::Readers).await;

    // then: neither admits her, as a guest's comments are always seen by the members
    for refused in [narrowed, widened] {
        refused.assert_status(StatusCode::UNAUTHORIZED);
    }
}
