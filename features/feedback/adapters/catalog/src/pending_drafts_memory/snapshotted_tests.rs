use eventsourcing::{AccountId, Agent};
use feedback_core::{
    About, Comment, CommentBlock, CommentRun, FeedbackId, PendingDraft, PendingDraftCatalog,
    ReadingCopyLink, ReadingCopyPlace, SectionLink, Visibility,
};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryPendingDraftCatalog;

fn a_draft(written_at: i64, visibility: Visibility) -> PendingDraft {
    PendingDraft {
        id: FeedbackId::generate(clock::at(written_at)),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyLink::from("copy_loom"),
            place: ReadingCopyPlace::Section(SectionLink::from("section_market")),
        },
        visibility,
        comment: Comment::new(vec![
            CommentBlock::Quote(vec![CommentRun::Text {
                text: "The boats came in.".to_owned(),
                emphasis: false,
                strong: true,
                link: None,
            }]),
            CommentBlock::Paragraph(vec![CommentRun::Text {
                text: "Slow.".to_owned(),
                emphasis: false,
                strong: false,
                link: Some("https://example.org".to_owned()),
            }]),
        ])
        .expect("a comment saying something is fine"),
        written_by: Agent::Account(AccountId::from("account_ada")),
        written_at: clock::at(written_at),
    }
}

#[tokio::test]
async fn the_drafts_put_back_still_wait_on_their_reading_copy() {
    // given: a comment and a remark drafted on a reading copy not heard of yet
    let drafts = InMemoryPendingDraftCatalog::new();
    let comment = a_draft(1_000, Visibility::Members);
    let remark = a_draft(2_000, Visibility::Readers);
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    drafts
        .keep(&mut transaction, &comment)
        .await
        .expect("keeping should succeed");
    drafts
        .keep(&mut transaction, &remark)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into drafts begun anew
    let begun_anew = InMemoryPendingDraftCatalog::new();
    begun_anew
        .put_back(drafts.held())
        .expect("the drafts read back what they wrote");

    // then: both are found as they were
    assert_eq!(
        begun_anew
            .found(&comment.id)
            .await
            .expect("reading should succeed"),
        Some(comment)
    );
    assert_eq!(
        begun_anew
            .found(&remark.id)
            .await
            .expect("reading should succeed"),
        Some(remark)
    );

    // and: they write what they were given
    assert_eq!(begun_anew.held(), drafts.held());
}

#[test]
fn a_draft_that_says_nothing_is_unreadable() {
    // given: drafts
    let drafts = InMemoryPendingDraftCatalog::new();
    let draft = FeedbackId::generate(clock::at(1_000));

    // when: a draft that says nothing is put back
    let put_back = drafts.put_back(json!([{
        "id": draft.to_string(),
        "about": { "ReadingCopy": { "reading_copy": "copy_loom", "place": "Whole" } },
        "visibility": "members",
        "comment": [],
        "written_by": "local",
        "written_at": "1970-01-01T00:16:40Z"
    }]));

    // then: it is refused, naming what could not be read
    assert!(put_back.is_err_and(|unreadable| unreadable.why.contains("a comment")));
}
