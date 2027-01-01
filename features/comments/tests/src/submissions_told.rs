use std::sync::Arc;

use access::HearsAccess;
use comments_contract::{
    AboutDTO, CommentBlockDTO, CommentDTO, CommentRunDTO, DraftCommentRequest, MentionedDTO,
    VisibilityDTO,
};
use eventsourcing::{
    AccountId, Agent, AggregateId, EventStore, GuestId, InMemoryEventStore, Version,
};
use guests_support::HearsGuestAccess;
use std::str::FromStr;

use comments_core::{
    CommentEvent, CommentId, GuestGiver, KIND, ReadingCopyLink, SharedSubject, Subject, Submission,
    Watcher,
};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

fn watching_the_copy() -> String {
    format!("/comments/watching?subject=reading_copy:{READING_COPY}")
}

/// The submission a piece was submitted in, as its events keep it.
async fn submission_of(events: &Arc<InMemoryEventStore<CommentEvent>>, piece: &str) -> Submission {
    events
        .read_from(None, &AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            CommentEvent::Submitted { submission } => submission,
            _ => None,
        })
        .expect("the piece was submitted in a submission")
}

async fn drafted_for_the_readers(
    server: &axum_test::TestServer,
    text: Vec<CommentBlockDTO>,
) -> CommentDTO {
    server
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Readers,
            about: support::a_passage(),
            text,
        })
        .await
        .json::<CommentDTO>()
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
    // given: the comments, ada, bea, otto and hedy watching the loom's copy
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    for account in ["account_ada", "account_bea", "account_otto", "account_hedy"] {
        support::as_(&comments, account)
            .put(&watching_the_copy())
            .await;
    }
    comments.settle().await;
    let otto = support::as_(&comments, "account_otto");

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
async fn comments_for_their_writer_alone_are_submitted_in_no_submission_nor_counted_in_the_others_one()
 {
    // given: the comments, ada watching the loom's copy
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    support::as_(&comments, "account_ada")
        .put(&watching_the_copy())
        .await;
    comments.settle().await;
    let otto = support::as_(&comments, "account_otto");

    // when: otto submits a comment for the members and one for himself alone, mentioning hedy
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    let own = otto
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: VisibilityDTO::Private,
            about: support::a_passage(),
            text: mentioning_hedy(),
        })
        .await
        .json::<CommentDTO>();
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: the comment for the members is submitted in a submission of one comment, telling ada
    let submission = submission_of(&events, &comment.id).await;
    assert_eq!(submission.comments, 1);
    assert_eq!(
        submission.watchers,
        [Watcher::Account(AccountId::from("account_ada"))]
    );
    // and: his own is submitted in none, and tells nobody it mentions
    let told: Vec<CommentEvent> = events
        .read_from(
            None,
            &AggregateId::from(own.id.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .map(|recorded| recorded.event)
        .filter(|event| {
            matches!(
                event,
                CommentEvent::Submitted { .. } | CommentEvent::Mentioned { .. }
            )
        })
        .collect();
    assert_eq!(told, [CommentEvent::Submitted { submission: None }]);
}

#[tokio::test]
async fn a_submission_nobody_watches_tells_nobody() {
    // given: the comments, nobody watching the loom's copy
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let otto = support::as_(&comments, "account_otto");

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
    // given: the comments, bea watching the loom's copy, who is then let go of as a reader
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    support::as_(&comments, "account_bea")
        .put(&watching_the_copy())
        .await;
    comments.settle().await;
    comments
        .remember_role(
            None,
            "project_loom",
            &AccountId::from("account_bea"),
            Version::of(6),
            None,
        )
        .await
        .expect("hearing bea let go of should succeed");
    let otto = support::as_(&comments, "account_otto");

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

async fn replied(server: &axum_test::TestServer, to: &str, said: &str) -> CommentDTO {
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
        .json::<CommentDTO>()
}

#[tokio::test]
async fn whoever_wrote_a_comment_and_whoever_replied_is_told_of_the_replies_on_it_but_not_their_own()
 {
    // given: the comments, and otto's comment submitted on the loom's copy
    let comments = wiring::a_workbench().await;
    let events = comments.events();
    let otto = support::as_(&comments, "account_otto");
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    comments.settle().await;

    // when: bea replies to it
    let bea = support::as_(&comments, "account_bea");
    let by_bea = replied(&bea, &comment.id, "Agreed.").await;
    comments.settle().await;

    // then: her reply is sent alone on the thread, telling otto, who wrote the comment
    let submission = submission_of(&events, &by_bea.id).await;
    assert_eq!(
        submission.subject,
        Subject::Comment(CommentId::from_str(&comment.id).expect("a piece's id"))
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
    // given: the comments, otto's comment submitted, and bea having replied to it
    let comments = wiring::a_workbench().await;
    let _ = comments.events();
    let otto = support::as_(&comments, "account_otto");
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();
    replied(
        &support::as_(&comments, "account_bea"),
        &comment.id,
        "Agreed.",
    )
    .await;
    comments.settle().await;
    let thread = Subject::Comment(CommentId::from_str(&comment.id).expect("a piece's id"));
    let watching = comments
        .watchers()
        .watchers_of(&thread)
        .await
        .expect("asking should succeed");
    assert_eq!(watching.len(), 2);

    // when: otto deletes his comment
    otto.delete(&format!("/comments/{}", comment.id))
        .await
        .assert_status(axum::http::StatusCode::NO_CONTENT);
    comments.settle().await;

    // then: nobody watches its thread any more
    let watching = comments
        .watchers()
        .watchers_of(&thread)
        .await
        .expect("asking should succeed");
    assert!(watching.is_empty());
}

/// The comments, having heard that marta, an account outside the loom project, joined its copy as herself,
/// and that priya, a guest without an account going by Priya, joined it too.
async fn guests_joined() -> crate::wiring::Fed {
    let comments = wiring::a_workbench().await;
    for guest in [
        Agent::Account(AccountId::from("account_marta")),
        Agent::Guest(GuestId::from("guest_priya")),
    ] {
        comments
            .let_guest_in(None, &guest, &the_copy_shared(), 1, clock::at(1_000))
            .await
            .expect("hearing of a guest who joined should succeed");
    }
    comments
        .remember_guest_name(None, &GuestId::from("guest_priya"), "Priya", 1)
        .await
        .expect("hearing a guest's name should succeed");

    comments
}

fn the_copy_shared() -> guests_support::Subject {
    guests_support::Subject::new("reading_copy", READING_COPY)
}

/// Marta's comment submitted on the copy, her watch on its thread heard.
async fn comment_by_marta(comments: &crate::wiring::Fed) -> CommentDTO {
    let marta = support::as_(comments, "account_marta");
    let comment = support::drafted(&marta, support::a_passage(), support::saying("Slow.")).await;
    support::submitting_on(&marta, READING_COPY)
        .await
        .assert_status_ok();
    comments.settle().await;

    comment
}

#[tokio::test]
async fn an_account_let_in_to_a_copy_is_told_of_the_replies_on_its_comment_where_it_reads_them() {
    // given: the comments, and marta's comment on the copy she was let in to
    let comments = guests_joined().await;
    let events = comments.events();
    let comment = comment_by_marta(&comments).await;

    // when: ada replies to it
    let by_ada = replied(&support::as_(&comments, "account_ada"), &comment.id, "Why?").await;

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
        // given: the comments, and marta's comment on the copy she was let in to, its thread watched by her
        let comments = guests_joined().await;
        let comment = comment_by_marta(&comments).await;
        let thread = Subject::Comment(CommentId::from_str(&comment.id).expect("a piece's id"));
        let marta = Agent::Account(AccountId::from("account_marta"));

        // when: she is shut out of the copy, or forgotten there, as the guests tell it
        match forgotten {
            false => comments
                .shut_guest_out(None, &marta, &the_copy_shared(), 2, clock::at(2_000))
                .await
                .expect("hearing a guest shut out should succeed"),
            true => comments
                .forget_guest(None, &marta, &the_copy_shared(), clock::at(2_000))
                .await
                .expect("hearing a guest forgotten should succeed"),
        }
        comments.settle().await;

        // then: nobody watches her thread any more
        assert!(
            comments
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
    // given: the comments, and marta, let back in to the copy at 3, watching the thread of her comment
    let comments = guests_joined().await;
    let marta = Agent::Account(AccountId::from("account_marta"));
    comments
        .let_guest_in(None, &marta, &the_copy_shared(), 3, clock::at(3_000))
        .await
        .expect("hearing a guest let back in should succeed");
    let comment = comment_by_marta(&comments).await;
    let thread = Subject::Comment(CommentId::from_str(&comment.id).expect("a piece's id"));

    // when: her being shut out at 2 is heard only now
    comments
        .shut_guest_out(None, &marta, &the_copy_shared(), 2, clock::at(2_000))
        .await
        .expect("hearing a guest shut out should succeed");
    comments.settle().await;

    // then: she still watches her thread
    assert_eq!(
        comments
            .watchers()
            .watchers_of(&thread)
            .await
            .expect("asking should succeed"),
        [AccountId::from("account_marta")]
    );
}

#[tokio::test]
async fn the_submission_and_reply_of_a_guest_name_them_as_a_guest() {
    // given: the comments, otto watching the copy, and priya and marta, guests on it
    let comments = guests_joined().await;
    let events = comments.events();
    support::as_(&comments, "account_otto")
        .put(&watching_the_copy())
        .await;
    let priya = support::as_guest(&comments, "guest_priya");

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
    let theirs = comment_by_marta(&comments).await;
    let by_marta = replied(
        &support::as_(&comments, "account_marta"),
        &theirs.id,
        "Also.",
    )
    .await;
    assert_eq!(
        submission_of(&events, &by_marta.id).await.by_a_guest,
        Some(GuestGiver { name: None })
    );
    // and: a reply of ada's, a member, names nobody as a guest
    let by_ada = replied(&support::as_(&comments, "account_ada"), &theirs.id, "Why?").await;
    assert_eq!(submission_of(&events, &by_ada.id).await.by_a_guest, None);
}
