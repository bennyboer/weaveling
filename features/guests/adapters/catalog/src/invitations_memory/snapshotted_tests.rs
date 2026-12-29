use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, InvitedKnownGuest,
    KnownProjectGuestId, LinkToken, Meant, ProjectLink, Purpose, ReadingCopyLink, Subject,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryGuestInvitationCatalog;

fn an_invitation(meant: Meant, token: &str, issued_at: i64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        id: GuestInvitationId::generate(clock::at(issued_at)),
        version: Version::of(1),
        subject: Subject::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
        project: ProjectLink::from("project_1"),
        issued_by: Some(AccountId::from("account_1")),
        issuer_membership_version: Some(Version::of(4)),
        meant,
        token: LinkToken::kept(token.to_owned()),
        joined: 0,
        asks_password: false,
        issued_at: clock::at(issued_at),
        withdrawn_at: None,
        deleted_at: None,
        known: None,
    }
}

#[tokio::test]
async fn the_invitations_put_back_are_listed_as_they_were() {
    // given: an invitation for anyone that asks a password and two joined through,
    // and one made for a known guest's address, withdrawn since
    let catalog = InMemoryGuestInvitationCatalog::new(InMemoryTombstones::new());
    let for_anyone = GuestInvitationSummary {
        joined: 2,
        asks_password: true,
        ..an_invitation(
            Meant::ForAnyone {
                purpose: Purpose::kept("Beta readers".to_owned()),
                at_most: Some(5),
            },
            "token_1",
            1_000,
        )
    };
    let for_an_address = GuestInvitationSummary {
        issuer_membership_version: None,
        withdrawn_at: Some(clock::at(3_000)),
        known: Some(InvitedKnownGuest {
            known: KnownProjectGuestId::generate(clock::at(100)),
            address_told: true,
        }),
        ..an_invitation(
            Meant::ForAddress(EmailAddress::new("ada@example.com").expect("a valid address")),
            "token_2",
            2_000,
        )
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&for_anyone, &for_an_address] {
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
    let begun_anew = InMemoryGuestInvitationCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: both invitations are listed as they were
    let mut listed = begun_anew
        .invitations_on(None, &for_anyone.subject)
        .await
        .expect("listing should succeed");
    listed.sort_by_key(|summary| summary.id);
    assert_eq!(listed, vec![for_anyone, for_an_address]);
    // and: it holds the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_invitations_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryGuestInvitationCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "listed": "nothing" }));

    // then: it is refused
    assert!(put_back.is_err());
}
