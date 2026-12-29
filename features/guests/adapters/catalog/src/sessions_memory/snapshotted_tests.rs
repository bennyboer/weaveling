use guests_core::{GuestId, GuestSession, GuestSessionDigest, GuestSessions};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryGuestSessions;

#[tokio::test]
async fn the_sessions_put_back_are_found_as_they_were() {
    // given: two sessions of two guests
    let sessions = InMemoryGuestSessions::new();
    let first = GuestSession::begun(GuestId::generate(clock::at(100)), clock::at(1_000));
    let second = GuestSession::begun(GuestId::generate(clock::at(200)), clock::at(2_000));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    sessions
        .open(
            &mut transaction,
            &GuestSessionDigest::kept("digest_1".to_owned()),
            &first,
        )
        .await
        .expect("opening should succeed");
    sessions
        .open(
            &mut transaction,
            &GuestSessionDigest::kept("digest_2".to_owned()),
            &second,
        )
        .await
        .expect("opening should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into sessions begun anew
    let begun_anew = InMemoryGuestSessions::new();
    begun_anew
        .put_back(sessions.held())
        .expect("the sessions read back what they wrote");

    // then: each is found by its digest as it was
    assert_eq!(
        begun_anew
            .find(&GuestSessionDigest::kept("digest_1".to_owned()))
            .await
            .expect("finding should succeed"),
        Some(first)
    );
    assert_eq!(
        begun_anew
            .find(&GuestSessionDigest::kept("digest_2".to_owned()))
            .await
            .expect("finding should succeed"),
        Some(second)
    );
    // and: they hold the same
    assert_eq!(begun_anew.held(), sessions.held());
}

#[test]
fn a_session_of_no_guest_is_unreadable() {
    // given: sessions
    let sessions = InMemoryGuestSessions::new();

    // when: a session is put back whose guest is no guest
    let put_back = sessions.put_back(json!([{
        "digest": "digest_1",
        "guest": "account_1",
        "begun": "2026-01-01T00:00:00Z",
        "until": "2026-01-08T00:00:00Z"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
