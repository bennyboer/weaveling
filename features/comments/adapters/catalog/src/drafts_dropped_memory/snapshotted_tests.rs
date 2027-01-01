use std::sync::Arc;

use comments_core::{ClosedReadingCopy, DraftsDropped, ReadingCopyLink};
use eventsourcing::Version;
use readings_support::{InMemoryKnownReadingCopies, KnownReadingCopies};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryDraftsDropped;

#[tokio::test]
async fn the_drafts_dropped_put_back_are_not_due_to_be_dropped_again() {
    // given: two reading copies closed, the drafts of one of them dropped
    let copies = Arc::new(InMemoryKnownReadingCopies::new(InMemoryTombstones::new()));
    let dropped = InMemoryDraftsDropped::new(copies.clone());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for (copy, open_until) in [("copy_loom", 100), ("copy_tide", 200)] {
        copies
            .remember_opening(
                &mut transaction,
                copy,
                "project_loom",
                Some(clock::at(open_until)),
                Version::of(1),
            )
            .await
            .expect("remembering should succeed");
    }
    dropped
        .mark_drafts_dropped(
            &mut transaction,
            &ClosedReadingCopy {
                copy: ReadingCopyLink::from("copy_loom"),
                closed_at: clock::at(100),
            },
        )
        .await
        .expect("marking should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into drafts dropped begun anew, beside the same copies
    let begun_anew = InMemoryDraftsDropped::new(copies);
    begun_anew
        .put_back(dropped.held())
        .expect("the drafts dropped read back what they wrote");

    // then: only the other copy still has drafts left
    assert_eq!(
        begun_anew
            .closed_with_drafts_left(clock::at(1_000), 10)
            .await
            .expect("reading should succeed"),
        vec![ClosedReadingCopy {
            copy: ReadingCopyLink::from("copy_tide"),
            closed_at: clock::at(200),
        }]
    );

    // and: they write what they were given
    assert_eq!(begun_anew.held(), dropped.held());
}

#[test]
fn a_closing_that_is_no_moment_is_unreadable() {
    // given: drafts dropped
    let copies = Arc::new(InMemoryKnownReadingCopies::new(InMemoryTombstones::new()));
    let dropped = InMemoryDraftsDropped::new(copies);

    // when: a copy closed at no moment is put back
    let put_back = dropped.put_back(json!([{ "copy": "copy_loom", "closed_at": 100 }]));

    // then: it is refused
    assert!(put_back.is_err());
}
