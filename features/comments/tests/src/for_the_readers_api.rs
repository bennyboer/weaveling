use axum::http::StatusCode;
use comments_contract::{
    AboutDTO, CommentBlockDTO, CommentCountDTO, CommentDTO, CommentRunDTO, DraftCommentRequest,
    MentionedDTO, VisibilityDTO, refused,
};
use comments_core::KnownProjectGuestLink;
use eventsourcing::{Agent, GuestId};
use guests_support::{HearsGuestAccess, Subject};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;
use crate::wiring::Fed;

async fn drafted_for_the_readers(
    server: &axum_test::TestServer,
    about: AboutDTO,
    said: &str,
) -> axum_test::TestResponse {
    server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Readers,
            about,
            text: support::saying(said),
        })
        .await
}

#[tokio::test]
async fn an_author_drafts_a_comment_for_the_readers_and_submits_it_with_the_others_each_kept_as_seen()
 {
    // given: the comments, and otto, an author of the loom
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");

    // when: he drafts a comment for the readers and one for the members, and submits them together
    let for_readers =
        drafted_for_the_readers(&otto, support::a_passage(), "Read this closely.").await;
    for_readers.assert_status(StatusCode::CREATED);
    let for_readers = for_readers.json::<CommentDTO>();
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Too slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: the comment for the readers was drafted as one, the comment as a comment
    assert_eq!(for_readers.visibility, VisibilityDTO::Readers);
    assert!(for_readers.draft);
    assert_eq!(comment.visibility, VisibilityDTO::Members);
    // and: both are given, each still what it is
    let given = support::on_the_copy(&otto).await;
    let kinds: Vec<(String, VisibilityDTO, bool)> = given
        .iter()
        .map(|piece| (piece.id.clone(), piece.visibility, piece.draft))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (for_readers.id, VisibilityDTO::Readers, false),
            (comment.id, VisibilityDTO::Members, false),
        ]
    );
    // and: the copy counts both as given, and only the comment as left to do
    let counted = otto
        .get(&format!(
            "/comments/counts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<CommentCountDTO>>();
    assert_eq!((counted[0].submitted, counted[0].not_done), (2, 1));
}

#[tokio::test]
async fn the_comments_given_is_asked_for_by_who_sees_it_and_nobody_else_is_heard_of() {
    // given: otto's comment for the readers and his comment for the members, both submitted
    let comments = wiring::a_workbench().await;
    let otto = support::as_(&comments, "account_otto");
    let for_readers = drafted_for_the_readers(&otto, support::a_passage(), "Read this closely.")
        .await
        .json::<CommentDTO>();
    let for_members =
        support::drafted(&otto, support::a_passage(), support::saying("Too slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    let on_the_copy = format!("/comments/on?subjects=reading_copy:{READING_COPY}");
    let ids = |found: Vec<CommentDTO>| found.into_iter().map(|piece| piece.id).collect::<Vec<_>>();

    // when: what the readers see is asked for, and what the members see
    let by_readers = otto.get(&format!("{on_the_copy}&seen_by=readers")).await;
    let by_members = otto.get(&format!("{on_the_copy}&seen_by=members")).await;

    // then: each finds its own comment alone
    by_readers.assert_status_ok();
    assert_eq!(ids(by_readers.json()), [for_readers.id]);
    by_members.assert_status_ok();
    assert_eq!(ids(by_members.json()), [for_members.id]);
    // and: anyone else seeing it is refused
    let unheard = otto.get(&format!("{on_the_copy}&seen_by=everyone")).await;
    unheard.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&unheard), refused::SEEN_BY_UNKNOWN);
}

#[tokio::test]
async fn comments_for_the_readers_are_written_by_the_owners_and_authors_alone() {
    // given: the comments, ada an owner and bea a reader of the loom
    let comments = wiring::a_workbench().await;

    // when: each drafts a comment for the readers
    let by_ada = drafted_for_the_readers(
        &support::as_(&comments, "account_ada"),
        support::a_passage(),
        "Mine.",
    )
    .await;
    let by_bea = drafted_for_the_readers(
        &support::as_(&comments, "account_bea"),
        support::a_passage(),
        "Mine too.",
    )
    .await;

    // then: the owner's is drafted
    by_ada.assert_status(StatusCode::CREATED);
    // and: the reader's is refused, as she may give comments alone
    by_bea.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        support::refusal(&by_bea),
        refused::FOR_THE_READERS_BY_AUTHORS
    );
    assert_eq!(
        support::on_the_copy(&support::as_(&comments, "account_bea")).await,
        vec![]
    );
}

#[tokio::test]
async fn a_reply_is_always_kept_for_the_members() {
    // given: a comment of ada's given on the copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let given = support::drafted(&ada, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();

    // when: otto, an author, asks to write for the readers on it as on a thread
    let replied = drafted_for_the_readers(
        &support::as_(&comments, "account_otto"),
        AboutDTO::Comment { comment: given.id },
        "Agreed.",
    )
    .await;

    // then: it is refused, as only a reading copy holds comments for the readers
    replied.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&replied), refused::SUBJECT_UNKNOWN);
}

/// The comments, with priya, a guest of the loom's copy who consents to be mentioned.
pub(crate) async fn priya_reading() -> Fed {
    let comments = wiring::a_workbench().await;
    let priya = GuestId::from("guest_priya");
    comments
        .let_guest_in(
            None,
            &Agent::Guest(priya.clone()),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    comments
        .remember_guest_name(None, &priya, "Priya", 1)
        .await
        .expect("hearing a guest's name should succeed");
    let known = KnownProjectGuestLink::from("known_guest_priya".to_owned());
    comments
        .remember_guest_known_as(None, &known, &priya, clock::at(1_000), 1)
        .await
        .expect("hearing of a known guest should succeed");
    comments
        .remember_consent_to_mentions(None, &known, true, clock::at(1_000), 2)
        .await
        .expect("hearing a consent should succeed");

    comments
}

/// A comment for the readers of otto's, an author of the loom, given on the copy.
async fn a_comment_for_the_readers_given(comments: &Fed) -> CommentDTO {
    let otto = support::as_(comments, "account_otto");
    let for_readers = drafted_for_the_readers(&otto, support::a_passage(), "Read this closely.")
        .await
        .json::<CommentDTO>();
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    for_readers
}

async fn replied(server: &axum_test::TestServer, to: &str, text: Vec<CommentBlockDTO>) -> String {
    let response = server
        .post("/comments")
        .json(&DraftCommentRequest {
            about: AboutDTO::Comment {
                comment: to.to_owned(),
            },
            visibility: VisibilityDTO::Members,
            text,
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<CommentDTO>().id
}

/// A comment naming priya, and saying a few words after.
fn naming_priya(then: &str) -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![
            CommentRunDTO::Mention {
                who: MentionedDTO::Guest {
                    guest: "guest_priya".to_owned(),
                },
                name: None,
                in_project: false,
            },
            CommentRunDTO::Text {
                text: then.to_owned(),
                emphasis: false,
                strong: false,
                link: None,
            },
        ],
    }]
}

async fn thread_of(server: &axum_test::TestServer, root: &str) -> Vec<String> {
    server
        .get(&format!("/comments/on?subjects=comment:{root}"))
        .await
        .json::<Vec<CommentDTO>>()
        .into_iter()
        .map(|reply| reply.id)
        .collect()
}

async fn replies_counted(server: &axum_test::TestServer, root: &str) -> u32 {
    server
        .get(&format!("/comments/counts?subjects=comment:{root}"))
        .await
        .json::<Vec<CommentCountDTO>>()[0]
        .submitted
}

#[tokio::test]
async fn a_guest_reads_the_authors_comments_for_the_readers_on_their_copy_beside_their_own_comments_and_no_one_else_s()
 {
    // given: priya reading the loom's copy, otto's comment for the readers given on it and another drafted,
    // ada's comment given, and priya's own
    let comments = priya_reading().await;
    let for_readers = a_comment_for_the_readers_given(&comments).await;
    drafted_for_the_readers(
        &support::as_(&comments, "account_otto"),
        support::a_passage(),
        "Not yet.",
    )
    .await
    .assert_status(StatusCode::CREATED);
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    let priya = support::as_guest(&comments, "guest_priya");
    let hers = support::drafted(&priya, support::a_passage(), support::saying("Lovely.")).await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();

    // when: she reads the comments on the copy
    let seen: Vec<(String, VisibilityDTO)> = support::on_the_copy(&priya)
        .await
        .into_iter()
        .map(|piece| (piece.id, piece.visibility))
        .collect();

    // then: she finds the comment for the readers given and her own comment, neither ada's comment nor the comment for the readers drafted
    assert_eq!(
        seen,
        vec![
            (for_readers.id, VisibilityDTO::Readers),
            (hers.id, VisibilityDTO::Members),
        ]
    );
}

#[tokio::test]
async fn in_a_thread_for_the_readers_a_guest_sees_their_own_replies_and_those_naming_them_and_members_see_all()
 {
    // given: priya reading the loom's copy, and otto's comment for the readers given on it
    let comments = priya_reading().await;
    let for_readers = a_comment_for_the_readers_given(&comments).await;
    let priya = support::as_guest(&comments, "guest_priya");
    let ada = support::as_(&comments, "account_ada");

    // when: priya replies to it, bea, a reader, replies, ada replies naming priya, and otto naming nobody
    let hers = replied(&priya, &for_readers.id, support::saying("A little vague.")).await;
    let beas = replied(
        &support::as_(&comments, "account_bea"),
        &for_readers.id,
        support::saying("Fine by me."),
    )
    .await;
    let naming = replied(&ada, &for_readers.id, naming_priya(" thank you.")).await;
    let ottos = replied(
        &support::as_(&comments, "account_otto"),
        &for_readers.id,
        support::saying("Noted."),
    )
    .await;

    // then: priya finds her own reply and the one naming her, and counts them alone
    assert_eq!(
        thread_of(&priya, &for_readers.id).await,
        vec![hers.clone(), naming.clone()]
    );
    assert_eq!(replies_counted(&priya, &for_readers.id).await, 2);
    assert_eq!(support::on_the_copy(&priya).await[0].replies, 2);
    // and: bea's reply is not there for her, even asked for by its id
    let asked = priya
        .get(&format!("/comments/pieces?ids={beas}"))
        .await
        .json::<Vec<CommentDTO>>();
    assert_eq!(asked, vec![]);
    // and: ada, a member, finds every reply
    assert_eq!(
        thread_of(&ada, &for_readers.id).await,
        vec![hers, beas, naming, ottos]
    );
    assert_eq!(replies_counted(&ada, &for_readers.id).await, 4);
}
