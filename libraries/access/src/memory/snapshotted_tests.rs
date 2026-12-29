use eventsourcing::{AccountId, Version};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAccess;
use crate::{KnownAccess, Role};

#[tokio::test]
async fn who_may_do_what_reads_the_same_after_putting_back() {
    // given: an owner and a member who left one project, a disbanded project,
    // a project in the trash, and an operator
    let access = InMemoryAccess::new();
    let owner = AccountId::from("account_owner");
    let left = AccountId::from("account_left");
    let operator = AccountId::from("account_operator");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    access
        .remember_role(
            &mut transaction,
            "project_1",
            &owner,
            Version::of(1),
            Some(Role::Owner),
            clock::at(1_000),
        )
        .await
        .expect("remembering should succeed");
    access
        .remember_role(
            &mut transaction,
            "project_1",
            &left,
            Version::of(3),
            None,
            clock::at(2_000),
        )
        .await
        .expect("remembering should succeed");
    access
        .remember_trash(&mut transaction, "project_1", Version::of(1), false)
        .await
        .expect("remembering should succeed");
    access
        .remember_trash(&mut transaction, "project_2", Version::of(4), true)
        .await
        .expect("remembering should succeed");
    access
        .remember_disbanded(
            &mut transaction,
            "project_3",
            Version::of(9),
            clock::at(3_000),
        )
        .await
        .expect("remembering should succeed");
    access
        .remember_operator(
            &mut transaction,
            &operator,
            Version::of(2),
            true,
            clock::at(1_000),
        )
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into access begun anew
    let begun_anew = InMemoryAccess::new();
    begun_anew
        .put_back(access.held())
        .expect("the access reads back what it wrote");

    // then: the owner keeps their role
    assert_eq!(
        begun_anew
            .role_of(None, "project_1", &owner)
            .await
            .expect("reading should succeed"),
        Some(Role::Owner)
    );
    // and: the one who left is still gone, at the version they left
    assert_eq!(
        begun_anew
            .role_of(None, "project_1", &left)
            .await
            .expect("reading should succeed"),
        None
    );
    assert_eq!(
        begun_anew
            .leaving_version_of(None, "project_1", &left)
            .await
            .expect("reading should succeed"),
        Some(Version::of(3))
    );
    // and: the trash and the disbanded project read as before
    assert!(
        begun_anew
            .is_in_the_trash(None, "project_2")
            .await
            .expect("reading should succeed")
    );
    assert!(
        !begun_anew
            .is_heard_of(None, "project_3")
            .await
            .expect("reading should succeed")
    );
    // and: the operator still operates
    assert!(
        begun_anew
            .operates(&operator)
            .await
            .expect("reading should succeed")
    );
    // and: what it holds is written the same
    assert_eq!(begun_anew.held(), access.held());
}

#[test]
fn what_is_not_access_is_unreadable() {
    // given: access
    let access = InMemoryAccess::new();

    // when: something else is put back
    let put_back = access.put_back(json!([]));

    // then: it is refused
    assert!(put_back.is_err());
}
