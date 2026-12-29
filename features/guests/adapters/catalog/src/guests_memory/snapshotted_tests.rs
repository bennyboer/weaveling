use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    AccessTokenDigest, GuestCatalog, GuestId, GuestInvitationId, GuestName, GuestSummary, Joiner,
    ProjectLink, Purpose, ReadingCopyLink, Subject, Through,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryGuestCatalog;

fn a_guest(
    invitation: GuestInvitationId,
    through: Through,
    who: Joiner,
    joined_at: i64,
) -> GuestSummary {
    GuestSummary {
        id: GuestId::generate(clock::at(joined_at)),
        version: Version::of(2),
        invitation,
        subject: Subject::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
        project: ProjectLink::from("project_1"),
        through,
        who,
        joined_at: clock::at(joined_at),
        shut_out_at: None,
        shut_out_settled: false,
    }
}

#[tokio::test]
async fn the_guests_put_back_are_listed_as_they_were() {
    // given: a guest without an account who left an address, shut out for good,
    // and an account that joined through another invitation
    let catalog = InMemoryGuestCatalog::new(InMemoryTombstones::new());
    let invitation = GuestInvitationId::generate(clock::at(500));
    let named = GuestSummary {
        shut_out_at: Some(clock::at(3_000)),
        shut_out_settled: true,
        ..a_guest(
            invitation,
            Through::Purpose(Purpose::kept("Beta readers".to_owned())),
            Joiner::Named {
                name: GuestName::kept("Ada".to_owned()),
                email: Some(EmailAddress::new("ada@example.com").expect("a valid address")),
                access_token: AccessTokenDigest::kept("digest_1".to_owned()),
            },
            1_000,
        )
    };
    let account = a_guest(
        invitation,
        Through::Account,
        Joiner::Account(AccountId::from("account_1")),
        2_000,
    );
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&named, &account] {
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
    let begun_anew = InMemoryGuestCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: both guests are listed as they were
    assert_eq!(
        begun_anew
            .guests_on(&named.subject)
            .await
            .expect("listing should succeed"),
        vec![named, account]
    );
    // and: it holds the same
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_guests_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryGuestCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!([{ "id": "guest_nonsense" }]));

    // then: it is refused
    assert!(put_back.is_err());
}
