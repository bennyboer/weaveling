use assets_core::AccountLimits;
use eventsourcing::AccountId;
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAccountLimits;

#[tokio::test]
async fn the_limits_put_back_are_given_as_they_were() {
    // given: two accounts given limits of their own
    let limits = InMemoryAccountLimits::new();
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    limits
        .give(&mut transaction, &AccountId::from("account_ada"), 1_000)
        .await
        .expect("giving should succeed");
    limits
        .give(&mut transaction, &AccountId::from("account_bo"), 2_000)
        .await
        .expect("giving should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into limits begun anew
    let begun_anew = InMemoryAccountLimits::new();
    begun_anew
        .put_back(limits.held())
        .expect("the limits read back what they wrote");

    // then: each account has its limit
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert_eq!(
        begun_anew
            .limit_of(&mut transaction, &AccountId::from("account_ada"))
            .await
            .expect("reading should succeed"),
        Some(1_000)
    );
    assert_eq!(
        begun_anew
            .limit_of(&mut transaction, &AccountId::from("account_bo"))
            .await
            .expect("reading should succeed"),
        Some(2_000)
    );
    // and: they hold the same as the limits they were taken from
    assert_eq!(begun_anew.held(), limits.held());
}

#[test]
fn a_limit_that_is_no_number_is_unreadable() {
    // given: limits
    let limits = InMemoryAccountLimits::new();

    // when: a limit that is no number is put back
    let put_back = limits.put_back(json!([{ "account": "account_ada", "most": "much" }]));

    // then: it is refused
    assert!(put_back.is_err());
}
