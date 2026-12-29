use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::json;
use transactions::Transactions;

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

const A_MOMENT: Duration = Duration::from_millis(50);

struct Remembered(Mutex<Value>);

impl Remembered {
    fn holding(held: Value) -> Arc<Self> {
        Arc::new(Self(Mutex::new(held)))
    }

    fn what_it_holds(&self) -> Value {
        self.0.lock().expect("nothing panics holding it").clone()
    }
}

impl Snapshotted for Remembered {
    fn held(&self) -> Value {
        self.what_it_holds()
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        *self.0.lock().expect("nothing panics holding it") = held;
        Ok(())
    }
}

#[tokio::test]
async fn what_the_stores_joined_hold_is_put_back_into_the_stores_of_a_new_start() {
    // given: two stores joined, each holding something
    let snapshots = Snapshots::new();
    snapshots
        .join("projects/catalog", Remembered::holding(json!(["Kept"])))
        .expect("the name is free");
    snapshots
        .join("ideas/catalog", Remembered::holding(json!({"idea": 1})))
        .expect("the name is free");

    // when: a snapshot is taken and put back into the same stores begun anew
    let snapshot = snapshots.taken().await;
    let started_anew = Snapshots::new();
    let projects = Remembered::holding(Value::Null);
    let ideas = Remembered::holding(Value::Null);
    started_anew
        .join("projects/catalog", projects.clone())
        .expect("the name is free");
    started_anew
        .join("ideas/catalog", ideas.clone())
        .expect("the name is free");
    started_anew
        .put_back(snapshot)
        .expect("the snapshot is of this format");

    // then: each holds again what it held
    assert_eq!(projects.what_it_holds(), json!(["Kept"]));
    assert_eq!(ideas.what_it_holds(), json!({"idea": 1}));
}

#[test]
fn a_part_no_store_joined_under_is_passed_over() {
    // given: a store joined, and a snapshot with a part of a store no longer there
    let snapshots = Snapshots::new();
    let projects = Remembered::holding(Value::Null);
    snapshots
        .join("projects/catalog", projects.clone())
        .expect("the name is free");
    let written = Snapshot {
        format: FORMAT,
        parts: BTreeMap::from([
            ("projects/catalog".to_owned(), json!(["Kept"])),
            ("gone/catalog".to_owned(), json!(["Lost"])),
        ]),
    };

    // when: it is put back
    let put_back = snapshots.put_back(written);

    // then: the store there takes its part, and the other is passed over
    assert_eq!(put_back, Ok(()));
    assert_eq!(projects.what_it_holds(), json!(["Kept"]));
}

#[test]
fn a_second_store_joining_under_a_name_taken_is_refused() {
    // given: a store joined
    let snapshots = Snapshots::new();
    snapshots
        .join("projects/catalog", Remembered::holding(Value::Null))
        .expect("the name is free");

    // when: another joins under the same name
    let joined = snapshots.join("projects/catalog", Remembered::holding(Value::Null));

    // then: it is refused, as one of them would be lost
    assert_eq!(
        joined,
        Err(SnapshotError::NameTaken {
            name: "projects/catalog".to_owned()
        })
    );
}

#[tokio::test]
async fn a_commit_is_a_change_and_a_rollback_is_not() {
    // given: transactions handed out by the snapshots
    let snapshots = Snapshots::new();
    let transactions = snapshots.transactions();

    // when: a transaction is rolled back
    drop(
        transactions
            .begin()
            .await
            .expect("beginning should succeed"),
    );

    // then: nothing changed
    assert!(
        tokio::time::timeout(A_MOMENT, snapshots.changed())
            .await
            .is_err()
    );

    // when: a transaction is committed while nobody waits
    transactions
        .begin()
        .await
        .expect("beginning should succeed")
        .finish()
        .await
        .expect("finishing should succeed");

    // then: the next wait ends at once
    assert!(
        tokio::time::timeout(A_MOMENT, snapshots.changed())
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_snapshot_is_taken_only_once_the_open_transaction_is_over() {
    // given: a store joined, and a transaction open on the transactions it writes in
    let snapshots = Snapshots::new();
    let projects = Remembered::holding(json!([]));
    snapshots
        .join("projects/catalog", projects.clone())
        .expect("the name is free");
    let transactions = snapshots.transactions();
    let open = transactions
        .begin()
        .await
        .expect("beginning should succeed");

    // when: a snapshot is taken while the transaction writes
    let taking = tokio::spawn({
        let snapshots = snapshots.clone();
        async move { snapshots.taken().await }
    });
    tokio::time::sleep(A_MOMENT).await;
    projects
        .put_back(json!(["Kept"]))
        .expect("the store takes it");
    open.finish().await.expect("finishing should succeed");
    let snapshot = tokio::time::timeout(A_MOMENT * 20, taking)
        .await
        .expect("the snapshot is taken once the transaction is over")
        .expect("taking should not panic");

    // then: it holds what the transaction wrote, never half of it
    assert_eq!(snapshot.parts["projects/catalog"], json!(["Kept"]));
}

#[tokio::test]
async fn without_snapshots_transactions_are_on_their_own_and_a_store_joins_nothing() {
    // given: no snapshots
    let snapshots = None;

    // when: transactions are handed out and a store joins
    let transactions = crate::transactions(snapshots);
    let joined = crate::join(
        snapshots,
        "projects/catalog",
        Remembered::holding(Value::Null),
    );

    // then: the transactions work on their own, and the joining is no error
    assert!(
        transactions
            .begin()
            .await
            .expect("beginning should succeed")
            .finish()
            .await
            .is_ok()
    );
    assert_eq!(joined, Ok(()));
}

#[tokio::test]
async fn with_snapshots_the_transactions_handed_out_are_watched_and_a_store_joins_them() {
    // given: snapshots
    let snapshots = Snapshots::new();

    // when: transactions are handed out, a store joins, and a transaction commits
    let transactions = crate::transactions(Some(&snapshots));
    crate::join(
        Some(&snapshots),
        "projects/catalog",
        Remembered::holding(json!(["Kept"])),
    )
    .expect("the name is free");
    transactions
        .begin()
        .await
        .expect("beginning should succeed")
        .finish()
        .await
        .expect("finishing should succeed");

    // then: the commit is a change
    assert!(
        tokio::time::timeout(A_MOMENT, snapshots.changed())
            .await
            .is_ok()
    );
    // and: the store is in the snapshot
    let snapshot = snapshots.taken().await;
    assert_eq!(snapshot.parts["projects/catalog"], json!(["Kept"]));
}

#[test]
fn a_part_a_store_cannot_read_back_is_refused_under_its_name() {
    // given: a store that cannot read what it is handed
    struct Unreading;
    impl Snapshotted for Unreading {
        fn held(&self) -> Value {
            Value::Null
        }

        fn put_back(&self, _held: Value) -> Result<(), Unreadable> {
            Err(Unreadable {
                why: "it is no list".to_owned(),
            })
        }
    }
    let snapshots = Snapshots::new();
    snapshots
        .join("projects/catalog", Arc::new(Unreading))
        .expect("the name is free");
    let written = Snapshot {
        format: FORMAT,
        parts: BTreeMap::from([("projects/catalog".to_owned(), json!({}))]),
    };

    // when: it is put back
    let put_back = snapshots.put_back(written);

    // then: it is refused, naming the part and why
    assert_eq!(
        put_back,
        Err(SnapshotError::Unreadable {
            part: "projects/catalog".to_owned(),
            why: "it is no list".to_owned()
        })
    );
}

#[test]
fn bytes_are_written_as_base64_and_read_back_as_they_were() {
    // given: some bytes
    let bytes = Bytes(vec![0, 1, 254, 255]);

    // when: they are written and read back
    let written = crate::written(&bytes);
    let read: Result<Bytes, Unreadable> = crate::read(written.clone());

    // then: they are written as base64 text
    assert_eq!(written, json!("AAH+/w=="));
    // and: read back as they were
    assert_eq!(read, Ok(bytes));
}

#[test]
fn text_that_is_no_base64_is_no_bytes() {
    // when: text that is no base64 is read as bytes
    let read: Result<Bytes, Unreadable> = crate::read(json!("not base64!"));

    // then: it is unreadable
    assert!(read.is_err());
}
