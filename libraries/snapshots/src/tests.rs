use std::collections::BTreeMap;

use super::*;

#[test]
fn a_snapshot_written_in_another_format_is_not_put_back() {
    // given: a snapshot written by a demo of another format
    let snapshots = Snapshots::new();
    let written = Snapshot {
        format: FORMAT + 1,
        parts: BTreeMap::new(),
    };

    // when: it is put back
    let put_back = snapshots.put_back(written);

    // then: it is refused, naming the format it was written in
    assert_eq!(
        put_back,
        Err(SnapshotError::OtherFormat { found: FORMAT + 1 })
    );
}

#[test]
fn a_snapshot_reads_back_as_it_was_written() {
    // given: a snapshot holding a part
    let written = Snapshot {
        format: FORMAT,
        parts: BTreeMap::from([("projects/catalog".to_owned(), serde_json::json!([1, 2]))]),
    };

    // when: it is written as JSON and read back
    let read: Snapshot = serde_json::from_str(&serde_json::to_string(&written).expect("it writes"))
        .expect("it reads");

    // then: it is the same
    assert_eq!(read, written);
}
