use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryRegistry;
use crate::Registry;

#[tokio::test]
async fn the_claims_put_back_are_held_as_they_were() {
    // given: two keys claimed
    let registry = InMemoryRegistry::new();
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    registry
        .claim(
            &mut transaction,
            "account-email",
            "ada@example.com",
            "account_1",
        )
        .await
        .expect("claiming should succeed");
    registry
        .claim(&mut transaction, "project-slug", "ashes", "project_7")
        .await
        .expect("claiming should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a registry begun anew
    let begun_anew = InMemoryRegistry::new();
    begun_anew
        .put_back(registry.held())
        .expect("the registry reads back what it wrote");

    // then: each key is held by the same id
    assert_eq!(
        begun_anew
            .holder("account-email", "ada@example.com")
            .await
            .expect("reading should succeed"),
        Some("account_1".to_owned())
    );
    assert_eq!(
        begun_anew
            .holder("project-slug", "ashes")
            .await
            .expect("reading should succeed"),
        Some("project_7".to_owned())
    );
}

#[test]
fn what_is_not_a_list_of_claims_is_unreadable() {
    // given: a registry
    let registry = InMemoryRegistry::new();

    // when: something else is put back
    let put_back = registry.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
