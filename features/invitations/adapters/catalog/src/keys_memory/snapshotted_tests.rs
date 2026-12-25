use invitations_core::TokenKeys;
use serde_json::json;
use snapshots::Snapshotted;

use super::InMemoryTokenKeys;

#[tokio::test]
async fn the_key_put_back_is_the_key_drawn_before() {
    // given: the keys of a process
    let keys = InMemoryTokenKeys::new();

    // when: what they hold is put back into keys begun anew
    let begun_anew = InMemoryTokenKeys::new();
    begun_anew
        .put_back(keys.held())
        .expect("the keys read back what they wrote");

    // then: they keep the same key
    assert_eq!(
        begun_anew.key().await.expect("a key is at hand"),
        keys.key().await.expect("a key is at hand")
    );
    assert_eq!(begun_anew.held(), keys.held());
}

#[test]
fn a_key_of_another_length_is_unreadable() {
    // given: the keys of a process
    let keys = InMemoryTokenKeys::new();

    // when: a key too short is put back
    let put_back = keys.put_back(json!({ "key": [1, 2, 3] }));

    // then: it is refused
    assert!(put_back.is_err());
}
