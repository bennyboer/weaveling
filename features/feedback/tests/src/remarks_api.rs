use axum::http::StatusCode;
use eventsourcing::{Agent, GuestId};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackCountDTO, FeedbackDTO,
    FeedbackKindDTO, MentionedDTO, refused,
};
use feedback_core::KnownProjectGuestLink;
use guest_access::{HearsGuestAccess, Subject};

use crate::support::{
    Fed, READING_COPY, a_passage, as_, as_guest, drafted, feedback, on_the_copy, refusal, saying,
    submitting_on,
};

async fn remarked(
    server: &axum_test::TestServer,
    about: AboutDTO,
    said: &str,
) -> axum_test::TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            kind: FeedbackKindDTO::Remark,
            about,
            comment: saying(said),
        })
        .await
}

#[tokio::test]
async fn an_author_drafts_a_remark_and_submits_it_with_their_comments_each_kept_as_what_it_is() {
    // given: the feedback, and otto, an author of the loom
    let feedback = feedback().await;
    let otto = as_(&feedback, "account_otto");

    // when: he drafts a remark and a comment, and submits them together
    let remark = remarked(&otto, a_passage(), "Read this closely.").await;
    remark.assert_status(StatusCode::CREATED);
    let remark = remark.json::<FeedbackDTO>();
    let comment = drafted(&otto, a_passage(), saying("Too slow.")).await;
    submitting_on(&otto, READING_COPY).await.assert_status_ok();

    // then: the remark was drafted as one, the comment as a comment
    assert_eq!(remark.kind, FeedbackKindDTO::Remark);
    assert!(remark.draft);
    assert_eq!(comment.kind, FeedbackKindDTO::Comment);
    // and: both are given, each still what it is
    let given = on_the_copy(&otto).await;
    let kinds: Vec<(String, FeedbackKindDTO, bool)> = given
        .iter()
        .map(|piece| (piece.id.clone(), piece.kind, piece.draft))
        .collect();
    assert_eq!(
        kinds,
        vec![
            (remark.id, FeedbackKindDTO::Remark, false),
            (comment.id, FeedbackKindDTO::Comment, false),
        ]
    );
    // and: the copy counts both as given, and only the comment as left to do
    let counted = otto
        .get(&format!(
            "/feedback/counts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<FeedbackCountDTO>>();
    assert_eq!((counted[0].submitted, counted[0].not_done), (2, 1));
}

#[tokio::test]
async fn a_remark_is_left_by_the_owners_and_authors_alone() {
    // given: the feedback, ada an owner and bea a reader of the loom
    let feedback = feedback().await;

    // when: each drafts a remark
    let by_ada = remarked(&as_(&feedback, "account_ada"), a_passage(), "Mine.").await;
    let by_bea = remarked(&as_(&feedback, "account_bea"), a_passage(), "Mine too.").await;

    // then: the owner's is drafted
    by_ada.assert_status(StatusCode::CREATED);
    // and: the reader's is refused, as she may give comments alone
    by_bea.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(refusal(&by_bea), refused::REMARKED_BY_AUTHORS);
    assert_eq!(on_the_copy(&as_(&feedback, "account_bea")).await, vec![]);
}

#[tokio::test]
async fn a_reply_is_never_a_remark() {
    // given: a comment of ada's given on the copy
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");
    let given = drafted(&ada, a_passage(), saying("Slow.")).await;
    submitting_on(&ada, READING_COPY).await.assert_status_ok();

    // when: otto, an author, asks to remark on it as on a thread
    let replied = remarked(
        &as_(&feedback, "account_otto"),
        AboutDTO::Feedback { feedback: given.id },
        "Agreed.",
    )
    .await;

    // then: it is refused, as only a reading copy holds remarks
    replied.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&replied), refused::SUBJECT_UNKNOWN);
}

/// The feedback, with priya, a guest of the loom's copy who consents to be mentioned.
async fn priya_reading() -> Fed {
    let feedback = feedback().await;
    let priya = GuestId::from("guest_priya");
    feedback
        .let_guest_in(
            None,
            &Agent::Guest(priya.clone()),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    feedback
        .remember_guest_name(None, &priya, "Priya", 1)
        .await
        .expect("hearing a guest's name should succeed");
    let known = KnownProjectGuestLink::from("known_guest_priya".to_owned());
    feedback
        .remember_guest_known_as(None, &known, &priya, clock::at(1_000))
        .await
        .expect("hearing of a known guest should succeed");
    feedback
        .remember_consent_to_mentions(None, &known, true, clock::at(1_000), 2)
        .await
        .expect("hearing a consent should succeed");

    feedback
}

/// A remark of otto's, an author of the loom, given on the copy.
async fn a_remark_given(feedback: &Fed) -> FeedbackDTO {
    let otto = as_(feedback, "account_otto");
    let remark = remarked(&otto, a_passage(), "Read this closely.")
        .await
        .json::<FeedbackDTO>();
    submitting_on(&otto, READING_COPY).await.assert_status_ok();

    remark
}

async fn replied(
    server: &axum_test::TestServer,
    to: &str,
    comment: Vec<CommentBlockDTO>,
) -> String {
    let response = server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about: AboutDTO::Feedback {
                feedback: to.to_owned(),
            },
            kind: FeedbackKindDTO::Comment,
            comment,
        })
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<FeedbackDTO>().id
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
        .get(&format!("/feedback/on?subjects=feedback:{root}"))
        .await
        .json::<Vec<FeedbackDTO>>()
        .into_iter()
        .map(|reply| reply.id)
        .collect()
}

async fn replies_counted(server: &axum_test::TestServer, root: &str) -> u32 {
    server
        .get(&format!("/feedback/counts?subjects=feedback:{root}"))
        .await
        .json::<Vec<FeedbackCountDTO>>()[0]
        .submitted
}

#[tokio::test]
async fn a_guest_reads_the_authors_remarks_on_their_copy_beside_their_own_feedback_and_no_one_else_s()
 {
    // given: priya reading the loom's copy, otto's remark given on it and another drafted,
    // ada's comment given, and priya's own
    let feedback = priya_reading().await;
    let remark = a_remark_given(&feedback).await;
    remarked(&as_(&feedback, "account_otto"), a_passage(), "Not yet.")
        .await
        .assert_status(StatusCode::CREATED);
    let ada = as_(&feedback, "account_ada");
    drafted(&ada, a_passage(), saying("Slow.")).await;
    submitting_on(&ada, READING_COPY).await.assert_status_ok();
    let priya = as_guest(&feedback, "guest_priya");
    let hers = drafted(&priya, a_passage(), saying("Lovely.")).await;
    submitting_on(&priya, READING_COPY).await.assert_status_ok();

    // when: she reads the feedback on the copy
    let seen: Vec<(String, FeedbackKindDTO)> = on_the_copy(&priya)
        .await
        .into_iter()
        .map(|piece| (piece.id, piece.kind))
        .collect();

    // then: she finds the remark given and her own comment, neither ada's comment nor the remark drafted
    assert_eq!(
        seen,
        vec![
            (remark.id, FeedbackKindDTO::Remark),
            (hers.id, FeedbackKindDTO::Comment),
        ]
    );
}

#[tokio::test]
async fn in_a_remark_s_thread_a_guest_sees_their_own_replies_and_those_naming_them_and_members_see_all()
 {
    // given: priya reading the loom's copy, and otto's remark given on it
    let feedback = priya_reading().await;
    let remark = a_remark_given(&feedback).await;
    let priya = as_guest(&feedback, "guest_priya");
    let ada = as_(&feedback, "account_ada");

    // when: priya replies to it, bea, a reader, replies, ada replies naming priya, and otto naming nobody
    let hers = replied(&priya, &remark.id, saying("A little vague.")).await;
    let beas = replied(
        &as_(&feedback, "account_bea"),
        &remark.id,
        saying("Fine by me."),
    )
    .await;
    let naming = replied(&ada, &remark.id, naming_priya(" thank you.")).await;
    let ottos = replied(
        &as_(&feedback, "account_otto"),
        &remark.id,
        saying("Noted."),
    )
    .await;

    // then: priya finds her own reply and the one naming her, and counts them alone
    assert_eq!(
        thread_of(&priya, &remark.id).await,
        vec![hers.clone(), naming.clone()]
    );
    assert_eq!(replies_counted(&priya, &remark.id).await, 2);
    assert_eq!(on_the_copy(&priya).await[0].replies, 2);
    // and: bea's reply is not there for her, even asked for by its id
    let asked = priya
        .get(&format!("/feedback/pieces?ids={beas}"))
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(asked, vec![]);
    // and: ada, a member, finds every reply
    assert_eq!(
        thread_of(&ada, &remark.id).await,
        vec![hers, beas, naming, ottos]
    );
    assert_eq!(replies_counted(&ada, &remark.id).await, 4);
}
