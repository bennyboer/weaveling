use eventsourcing::AccountId;
use invitations_core::{
    DeclineReason, InvitationCatalog, InvitationId, InvitationSummary, Outcome, ProjectLink, Role,
    Scope,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryInvitationCatalog;

#[tokio::test]
async fn the_invitations_put_back_are_found_as_they_were() {
    // given: an open invitation to the instance and a declined one into a project
    let catalog = InMemoryInvitationCatalog::new(InMemoryTombstones::new());
    let open = crate::invitations_suite::a_summary(
        InvitationId::generate(clock::at(1_000)),
        "grace@example.com",
    );
    let declined = InvitationSummary {
        scope: Scope::Project {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
        },
        for_account: Some(AccountId::from("account_ada")),
        outcome: Outcome::Declined(DeclineReason::TurnedDown),
        ..crate::invitations_suite::a_summary(
            InvitationId::generate(clock::at(2_000)),
            "ada@example.com",
        )
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&open, &declined] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryInvitationCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: both invitations are found as they were
    for summary in [open, declined] {
        assert_eq!(
            begun_anew
                .with_digest(&summary.digest)
                .await
                .expect("finding should succeed"),
            Some(summary)
        );
    }
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn an_invitation_without_an_id_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryInvitationCatalog::new(InMemoryTombstones::new());

    // when: an invitation with an id that is none is put back
    let put_back = catalog.put_back(json!([{
        "id": "nothing",
        "version": 1,
        "to": "grace@example.com",
        "digest": "digest",
        "scope": "Instance",
        "for_account": null,
        "issued_by": null,
        "issued_at": "1970-01-01T00:16:40Z",
        "until": "1970-01-01T00:16:40Z",
        "outcome": "Open",
        "retire_after": "1970-01-01T00:16:40Z"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
