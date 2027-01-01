use std::sync::Arc;

use access::HearsAccess;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventStore, GuestId, InMemoryEventStore, Version,
};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, MentionedDTO,
    VisibilityDTO,
};
use guests_support::HearsGuestAccess;
use std::str::FromStr;

use feedback_core::{
    FeedbackEvent, FeedbackId, GuestGiver, KIND, ReadingCopyLink, SharedSubject, Subject,
    Submission, Watcher,
};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

fn watching_the_copy() -> String {
    format!("/feedback/watching?subject=reading_copy:{READING_COPY}")
}

/// The submission a piece was submitted in, as its events keep it.
async fn submission_of(events: &Arc<InMemoryEventStore<FeedbackEvent>>, piece: &str) -> Submission {
    events
        .read_from(None, &AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            FeedbackEvent::Submitted { submission } => submission,
            _ => None,
        })
        .expect("the piece was submitted in a submission")
}

async fn drafted_for_the_readers(
    server: &axum_test::TestServer,
    comment: Vec<CommentBlockDTO>,
) -> FeedbackDTO {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: VisibilityDTO::Readers,
            about: support::a_passage(),
            comment,
        })
        .await
        .json::<FeedbackDTO>()
}

fn mentioning_hedy() -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![
            CommentRunDTO::Mention {
                who: MentionedDTO::Account {
                    account: "account_hedy".to_owned(),
                },
                name: None,
                in_project: false,
            },
            CommentRunDTO::Text {
                text: " look here.".to_owned(),
                emphasis: false,
                strong: false,
                link: None,
            },
        ],
    }]
}

#[tokio::test]
async fn a_submission_counts_its_comments_and_tells_whoever_watches_but_its_giver_and_whom_it_mentions()
 {
    // given: the feedback, ada, bea, otto and hedy watching the loom's copy
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    for account in ["account_ada", "account_bea", "account_otto", "account_hedy"] {
        support::as_(&feedback, account)
            .put(&watching_the_copy())
            .await;
    }
    feedback.settle().await;
    let otto = support::as_(&feedback, "account_otto");

    // when: otto submits a comment for the members and two for the readers, one of them mentioning hedy
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    let for_readers = drafted_for_the_readers(&otto, support::saying("Read closely.")).await;
    let mentioning = drafted_for_the_readers(&otto, mentioning_hedy()).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: each piece carries the same submission, of one comment for the members and two for the readers
    let submission = submission_of(&events, &comment.id).await;
    assert_eq!(submission_of(&events, &for_readers.id).await, submission);
    assert_eq!(submission_of(&events, &mentioning.id).await, submission);
    assert_eq!(submission.comments, 3);
    // and: it tells ada and bea, but neither otto, who gave it, nor hedy, told of it as mentioned
    assert_eq!(
        submission.watchers,
        [
            Watcher::Account(AccountId::from("account_ada")),
            Watcher::Account(AccountId::from("account_bea"))
        ]
    );
}

#[tokio::test]
async fn a_submission_nobody_watches_tells_nobody() {
    // given: the feedback, nobody watching the loom's copy
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    let otto = support::as_(&feedback, "account_otto");

    // when: otto submits a comment
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: its submission tells nobody
    let submission = submission_of(&events, &comment.id).await;
    assert_eq!(submission.comments, 1);
    assert!(submission.watchers.is_empty());
}

#[tokio::test]
async fn a_watcher_who_may_no_longer_read_the_project_is_not_told() {
    // given: the feedback, bea watching the loom's copy, who is then let go of as a reader
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    support::as_(&feedback, "account_bea")
        .put(&watching_the_copy())
        .await;
    feedback.settle().await;
    feedback
        .remember_role(
            None,
            "project_loom",
            &AccountId::from("account_bea"),
            Version::of(6),
            None,
        )
        .await
        .expect("hearing bea let go of should succeed");
    let otto = support::as_(&feedback, "account_otto");

    // when: otto submits a comment
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: bea is not told
    assert!(
        submission_of(&events, &comment.id)
            .await
            .watchers
            .is_empty()
    );
}

async fn replied(server: &axum_test::TestServer, to: &str, said: &str) -> FeedbackDTO {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: VisibilityDTO::Members,
            about: AboutDTO::Feedback {
                feedback: to.to_owned(),
            },
            comment: support::saying(said),
        })
        .await
        .json::<FeedbackDTO>()
}

#[tokio::test]
async fn whoever_wrote_a_comment_and_whoever_replied_is_told_of_the_replies_on_it_but_not_their_own()
 {
    // given: the feedback, and otto's comment submitted on the loom's copy
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    let otto = support::as_(&feedback, "account_otto");
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    feedback.settle().await;

    // when: bea replies to it
    let bea = support::as_(&feedback, "account_bea");
    let by_bea = replied(&bea, &comment.id, "Agreed.").await;
    feedback.settle().await;

    // then: her reply is sent alone on the thread, telling otto, who wrote the comment
    let submission = submission_of(&events, &by_bea.id).await;
    assert_eq!(
        submission.subject,
        Subject::Feedback(FeedbackId::from_str(&comment.id).expect("a piece's id"))
    );
    assert_eq!(submission.comments, 1);
    assert_eq!(
        submission.watchers,
        [Watcher::Account(AccountId::from("account_otto"))]
    );

    // when: otto replies in turn
    let by_otto = replied(&otto, &comment.id, "Thanks.").await;

    // then: his reply tells bea, who replied before, and not himself
    assert_eq!(
        submission_of(&events, &by_otto.id).await.watchers,
        [Watcher::Account(AccountId::from("account_bea"))]
    );
}

#[tokio::test]
async fn a_comment_deleted_takes_the_watches_on_its_thread_with_it() {
    // given: the feedback, otto's comment submitted, and bea having replied to it
    let feedback = wiring::a_workbench().await;
    let _ = feedback.events();
    let otto = support::as_(&feedback, "account_otto");
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    replied(
        &support::as_(&feedback, "account_bea"),
        &comment.id,
        "Agreed.",
    )
    .await;
    feedback.settle().await;
    let thread = Subject::Feedback(FeedbackId::from_str(&comment.id).expect("a piece's id"));
    let watching = feedback
        .watchers()
        .watchers_of(&thread)
        .await
        .expect("asking should succeed");
    assert_eq!(watching.len(), 2);

    // when: otto deletes his comment
    otto.delete(&format!("/feedback/{}", comment.id))
        .await
        .assert_status(axum::http::StatusCode::NO_CONTENT);
    feedback.settle().await;

    // then: nobody watches its thread any more
    let watching = feedback
        .watchers()
        .watchers_of(&thread)
        .await
        .expect("asking should succeed");
    assert!(watching.is_empty());
}

/// The feedback, having heard that marta, an account outside the loom project, joined its copy as herself,
/// and that priya, a guest without an account going by Priya, joined it too.
async fn guests_joined() -> crate::wiring::Fed {
    let feedback = wiring::a_workbench().await;
    for guest in [
        Agent::Account(AccountId::from("account_marta")),
        Agent::Guest(GuestId::from("guest_priya")),
    ] {
        feedback
            .let_guest_in(None, &guest, &the_copy_shared(), 1, clock::at(1_000))
            .await
            .expect("hearing of a guest who joined should succeed");
    }
    feedback
        .remember_guest_name(None, &GuestId::from("guest_priya"), "Priya", 1)
        .await
        .expect("hearing a guest's name should succeed");

    feedback
}

fn the_copy_shared() -> guests_support::Subject {
    guests_support::Subject::new("reading_copy", READING_COPY)
}

/// Marta's comment submitted on the copy, her watch on its thread heard.
async fn comment_by_marta(feedback: &crate::wiring::Fed) -> FeedbackDTO {
    let marta = support::as_(feedback, "account_marta");
    let comment = support::drafted(&marta, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&marta, READING_COPY)
        .await
        .assert_status_ok();
    feedback.settle().await;

    comment
}

#[tokio::test]
async fn an_account_let_in_to_a_copy_is_told_of_the_replies_on_its_comment_where_it_reads_them() {
    // given: the feedback, and marta's comment on the copy she was let in to
    let feedback = guests_joined().await;
    let events = feedback.events();
    let comment = comment_by_marta(&feedback).await;

    // when: ada replies to it
    let by_ada = replied(&support::as_(&feedback, "account_ada"), &comment.id, "Why?").await;

    // then: marta is told, in the copy shared with her
    assert_eq!(
        submission_of(&events, &by_ada.id).await.watchers,
        [Watcher::AccountAsGuest {
            account: AccountId::from("account_marta"),
            subject: SharedSubject::ReadingCopy(ReadingCopyLink::from(READING_COPY)),
        }]
    );
}

#[tokio::test]
async fn an_account_shut_out_of_its_copy_or_forgotten_there_watches_its_threads_there_no_more() {
    for forgotten in [false, true] {
        // given: the feedback, and marta's comment on the copy she was let in to, its thread watched by her
        let feedback = guests_joined().await;
        let comment = comment_by_marta(&feedback).await;
        let thread = Subject::Feedback(FeedbackId::from_str(&comment.id).expect("a piece's id"));
        let marta = Agent::Account(AccountId::from("account_marta"));

        // when: she is shut out of the copy, or forgotten there, as the guests tell it
        match forgotten {
            false => feedback
                .shut_guest_out(None, &marta, &the_copy_shared(), 2, clock::at(2_000))
                .await
                .expect("hearing a guest shut out should succeed"),
            true => feedback
                .forget_guest(None, &marta, &the_copy_shared(), clock::at(2_000))
                .await
                .expect("hearing a guest forgotten should succeed"),
        }
        feedback.settle().await;

        // then: nobody watches her thread any more
        assert!(
            feedback
                .watchers()
                .watchers_of(&thread)
                .await
                .expect("asking should succeed")
                .is_empty(),
            "forgotten: {forgotten}"
        );
    }
}

#[tokio::test]
async fn a_shut_out_heard_after_being_let_back_in_leaves_the_watches_as_they_are() {
    // given: the feedback, and marta, let back in to the copy at 3, watching the thread of her comment
    let feedback = guests_joined().await;
    let marta = Agent::Account(AccountId::from("account_marta"));
    feedback
        .let_guest_in(None, &marta, &the_copy_shared(), 3, clock::at(3_000))
        .await
        .expect("hearing a guest let back in should succeed");
    let comment = comment_by_marta(&feedback).await;
    let thread = Subject::Feedback(FeedbackId::from_str(&comment.id).expect("a piece's id"));

    // when: her being shut out at 2 is heard only now
    feedback
        .shut_guest_out(None, &marta, &the_copy_shared(), 2, clock::at(2_000))
        .await
        .expect("hearing a guest shut out should succeed");
    feedback.settle().await;

    // then: she still watches her thread
    assert_eq!(
        feedback
            .watchers()
            .watchers_of(&thread)
            .await
            .expect("asking should succeed"),
        [AccountId::from("account_marta")]
    );
}

#[tokio::test]
async fn the_submission_and_reply_of_a_guest_name_them_as_a_guest() {
    // given: the feedback, otto watching the copy, and priya and marta, guests on it
    let feedback = guests_joined().await;
    let events = feedback.events();
    support::as_(&feedback, "account_otto")
        .put(&watching_the_copy())
        .await;
    let priya = support::as_guest(&feedback, "guest_priya");

    // when: priya submits a comment
    let comment = support::drafted(&priya, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();

    // then: its submission names her as a guest, by the name she goes by
    assert_eq!(
        submission_of(&events, &comment.id).await.by_a_guest,
        Some(GuestGiver {
            name: Some("Priya".to_owned())
        })
    );
    // and: a reply of marta's, an account outside the project, names her as a guest by her account alone
    let theirs = comment_by_marta(&feedback).await;
    let by_marta = replied(
        &support::as_(&feedback, "account_marta"),
        &theirs.id,
        "Also.",
    )
    .await;
    assert_eq!(
        submission_of(&events, &by_marta.id).await.by_a_guest,
        Some(GuestGiver { name: None })
    );
    // and: a reply of ada's, a member, names nobody as a guest
    let by_ada = replied(&support::as_(&feedback, "account_ada"), &theirs.id, "Why?").await;
    assert_eq!(submission_of(&events, &by_ada.id).await.by_a_guest, None);
}
