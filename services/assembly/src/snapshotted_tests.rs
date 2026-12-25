use std::sync::Arc;

use clock::SystemClock;

use crate::{Accounts, Adapters, Snapshots};

#[tokio::test]
async fn with_accounts_every_store_kept_in_memory_joins_the_snapshots_under_a_name_of_its_own() {
    // given: snapshots
    let snapshots = Snapshots::new();

    // when: the instance is kept in memory with accounts, every store joining them
    let _adapters =
        Adapters::snapshotted(Accounts::On, Arc::new(SystemClock), snapshots.clone()).await;

    // then: every feature's stores are in the snapshot
    let snapshot = snapshots.taken().await;
    for part in [
        "accounts/secrets",
        "assets/contents",
        "blocks/catalog",
        "feedback/feedback",
        "guests/sessions",
        "invitations/keys",
        "members/catalog",
        "messaging/deliveries",
        "notifications/settings",
        "projects/catalog",
        "readings/copies",
        "scenes/store",
    ] {
        assert!(snapshot.parts.contains_key(part), "{part} is missing");
    }
}

#[tokio::test]
async fn what_an_empty_instance_holds_is_put_back_into_one_started_anew() {
    // given: the instance kept in memory with accounts, and a snapshot of it
    let snapshots = Snapshots::new();
    let _adapters =
        Adapters::snapshotted(Accounts::On, Arc::new(SystemClock), snapshots.clone()).await;
    let snapshot = snapshots.taken().await;

    // when: it is put back into an instance started anew
    let started_anew = Snapshots::new();
    let _anew =
        Adapters::snapshotted(Accounts::On, Arc::new(SystemClock), started_anew.clone()).await;
    let put_back = started_anew.put_back(snapshot.clone());

    // then: every part reads back
    assert_eq!(put_back, Ok(()));
    // and: the instance started anew holds the same
    assert_eq!(started_anew.taken().await, snapshot);
}
