use eventsourcing::Version;
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownReadingCopies;
use crate::{KnownReadingCopies, ReadingCopyNames, ReadingCopyOpenings};

#[tokio::test]
async fn the_reading_copies_put_back_are_known_as_they_were() {
    // given: one reading copy named and open until a moment, another open for good
    let reading_copies = InMemoryKnownReadingCopies::new(InMemoryTombstones::new());
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    reading_copies
        .remember_name(
            &mut transaction,
            "copy_1",
            "project_1",
            "Draft",
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    reading_copies
        .remember_opening(
            &mut transaction,
            "copy_1",
            "project_1",
            Some(clock::at(5_000)),
            Version::of(2),
        )
        .await
        .expect("remembering should succeed");
    reading_copies
        .remember_opening(
            &mut transaction,
            "copy_2",
            "project_2",
            None,
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into reading copies begun anew
    let begun_anew = InMemoryKnownReadingCopies::new(InMemoryTombstones::new());
    begun_anew
        .put_back(reading_copies.held())
        .expect("the reading copies read back what they wrote");

    // then: the first keeps its name
    let names = begun_anew
        .names_of(None, &["copy_1", "copy_2"])
        .await
        .expect("reading should succeed");
    assert_eq!(names.get("copy_1").map(String::as_str), Some("Draft"));
    assert_eq!(names.get("copy_2"), None);

    // and: each keeps its project and until when it is open
    let openings = begun_anew
        .openings_of(None, &["copy_1", "copy_2"])
        .await
        .expect("reading should succeed");
    let first = openings.get("copy_1").expect("the first is open");
    assert_eq!(first.project, "project_1");
    assert_eq!(first.open_until, Some(clock::at(5_000)));
    let second = openings.get("copy_2").expect("the second is open");
    assert_eq!(second.project, "project_2");
    assert_eq!(second.open_until, None);
}

#[test]
fn what_is_not_a_list_of_reading_copies_is_unreadable() {
    // given: known reading copies
    let reading_copies = InMemoryKnownReadingCopies::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = reading_copies.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
