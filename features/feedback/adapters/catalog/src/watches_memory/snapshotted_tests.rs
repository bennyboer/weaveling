use eventsourcing::AccountId;
use feedback_core::{FeedbackId, ReadingCopyLink, Subject, WatchCatalog};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryWatchCatalog;

#[tokio::test]
async fn the_watches_put_back_tell_the_same_watchers() {
    // given: two accounts watching a reading copy, one of them a piece of feedback too
    let watches = InMemoryWatchCatalog::new();
    let copy = Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"));
    let piece = Subject::Feedback(FeedbackId::generate(clock::at(1_000)));
    let ada = AccountId::from("account_ada");
    let bea = AccountId::from("account_bea");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    watches
        .keep(&mut transaction, &ada, &[copy.clone(), piece.clone()])
        .await
        .expect("keeping should succeed");
    watches
        .keep(&mut transaction, &bea, std::slice::from_ref(&copy))
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into watches begun anew
    let begun_anew = InMemoryWatchCatalog::new();
    begun_anew
        .put_back(watches.held())
        .expect("the watches read back what they wrote");

    // then: each subject has the same watchers
    let mut watching_the_copy = begun_anew
        .watchers_of(&copy)
        .await
        .expect("reading should succeed");
    watching_the_copy.sort_by(|one, other| one.as_str().cmp(other.as_str()));
    assert_eq!(watching_the_copy, vec![ada.clone(), bea]);
    assert_eq!(
        begun_anew
            .watchers_of(&piece)
            .await
            .expect("reading should succeed"),
        vec![ada]
    );

    // and: they write what they were given
    assert_eq!(begun_anew.held(), watches.held());
}

#[test]
fn a_watched_piece_that_is_no_piece_of_feedback_is_unreadable() {
    // given: watches
    let watches = InMemoryWatchCatalog::new();

    // when: a watch of what is no piece of feedback is put back
    let put_back = watches.put_back(json!([{
        "account": "account_ada",
        "subject": { "feedback": "not a piece" }
    }]));

    // then: it is refused, naming what could not be read
    assert!(put_back.is_err_and(|unreadable| unreadable.why.contains("not a piece")));
}
