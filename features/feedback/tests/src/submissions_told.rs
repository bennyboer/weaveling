use std::sync::Arc;

use access::HearsAccess;
use eventsourcing::{AccountId, AggregateId, EventStore, InMemoryEventStore, Version};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, FeedbackKindDTO,
    MentionedDTO,
};
use std::str::FromStr;

use feedback_core::{FeedbackEvent, FeedbackId, KIND, Subject, Submission};

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;

fn watching_the_copy() -> String {
    format!("/feedback/watching?subject=reading_copy:{READING_COPY}")
}

/// The submission a piece was submitted in, as its events keep it.
async fn submission_of(events: &Arc<InMemoryEventStore<FeedbackEvent>>, piece: &str) -> Submission {
    events
        .read_from(&AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .find_map(|recorded| match recorded.event {
            FeedbackEvent::Submitted { submission } => submission,
            _ => None,
        })
        .expect("the piece was submitted in a submission")
}

async fn remarked(server: &axum_test::TestServer, comment: Vec<CommentBlockDTO>) -> FeedbackDTO {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            kind: FeedbackKindDTO::Remark,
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
async fn a_submission_counts_its_comments_and_remarks_and_tells_whoever_watches_but_its_giver_and_whom_it_mentions()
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

    // when: otto submits a comment and two remarks, one of them mentioning hedy
    let comment = support::drafted(&otto, support::a_passage(), support::saying("Slow.")).await;
    let remark = remarked(&otto, support::saying("Read closely.")).await;
    let mentioning = remarked(&otto, mentioning_hedy()).await;
    support::submitting_on(&otto, READING_COPY)
        .await
        .assert_status_ok();

    // then: each piece carries the same submission, of one comment and two remarks
    let submission = submission_of(&events, &comment.id).await;
    assert_eq!(submission_of(&events, &remark.id).await, submission);
    assert_eq!(submission_of(&events, &mentioning.id).await, submission);
    assert_eq!((submission.comments, submission.remarks), (1, 2));
    // and: it tells ada and bea, but neither otto, who gave it, nor hedy, told of it as mentioned
    assert_eq!(
        submission.watchers,
        [
            AccountId::from("account_ada"),
            AccountId::from("account_bea")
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
    assert_eq!((submission.comments, submission.remarks), (1, 0));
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
            kind: FeedbackKindDTO::Comment,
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
    assert_eq!((submission.comments, submission.remarks), (1, 0));
    assert_eq!(submission.watchers, [AccountId::from("account_otto")]);

    // when: otto replies in turn
    let by_otto = replied(&otto, &comment.id, "Thanks.").await;

    // then: his reply tells bea, who replied before, and not himself
    assert_eq!(
        submission_of(&events, &by_otto.id).await.watchers,
        [AccountId::from("account_bea")]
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
