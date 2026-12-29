use eventsourcing::{AccountId, Version};
use members_core::{
    Leaving, Member, Membership, MembershipCatalog, Pictured, ProjectLink, ProjectMembers, Role,
};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryMembershipCatalog;

#[tokio::test]
async fn the_members_leavings_and_pictures_put_back_read_as_they_were() {
    // given: a project with an owner and a reader, a reader leaving, and the owner's picture
    let catalog = InMemoryMembershipCatalog::new();
    let ada = AccountId::from("account_ada");
    let bo = AccountId::from("account_bo");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .remember(
            &mut transaction,
            &ProjectMembers {
                project: ProjectLink::from("project_1"),
                version: Version::of(2),
                members: vec![
                    Member {
                        account: ada.clone(),
                        role: Role::Owner,
                    },
                    Member {
                        account: bo.clone(),
                        role: Role::Reader,
                    },
                ],
            },
        )
        .await
        .expect("remembering should succeed");
    catalog
        .remember_leaving(
            &mut transaction,
            &bo,
            Version::of(3),
            Some(clock::at(9_000)),
            clock::at(1_000),
        )
        .await
        .expect("remembering should succeed");
    catalog
        .remember_picture(
            &mut transaction,
            &ada,
            Version::of(4),
            Some("picture_1"),
            clock::at(2_000),
        )
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryMembershipCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: each member holds the role they held
    assert_eq!(
        begun_anew
            .memberships_of(None, &bo)
            .await
            .expect("reading should succeed"),
        vec![Membership {
            project: ProjectLink::from("project_1"),
            role: Role::Reader,
        }]
    );
    assert_eq!(
        begun_anew
            .role_of(None, &ProjectLink::from("project_1"), &ada)
            .await
            .expect("reading should succeed"),
        Some(Role::Owner)
    );
    // and: the reader is leaving until then
    assert_eq!(
        begun_anew
            .leaving(std::slice::from_ref(&bo))
            .await
            .expect("reading should succeed"),
        vec![Leaving {
            account: bo,
            until: clock::at(9_000),
        }]
    );
    // and: the owner has their picture
    assert_eq!(
        begun_anew
            .pictures(std::slice::from_ref(&ada))
            .await
            .expect("reading should succeed"),
        vec![Pictured {
            account: ada,
            picture: "picture_1".to_owned(),
        }]
    );
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_member_without_a_role_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryMembershipCatalog::new();

    // when: a member holding no known role is put back
    let put_back = catalog.put_back(json!({
        "projects": [{
            "project": "project_1",
            "version": 1,
            "members": [{ "account": "account_ada", "role": "Overlord" }]
        }],
        "leaving": [],
        "pictures": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
