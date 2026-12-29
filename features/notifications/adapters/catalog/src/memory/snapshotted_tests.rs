use email::EmailAddress;
use eventsourcing::AccountId;
use notifications_core::{
    About, Channel, Channels, FeedbackLink, InvitationLink, InvitedInto, NoticeCatalog,
    NoticeSummary, ProjectLink, Quote, Quoted, ReadingCopyLink, Role, Sharable, Undelivered,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryNoticeCatalog;

#[tokio::test]
async fn the_notices_and_claims_put_back_are_listed_as_they_were() {
    // given: a role changed, a mention quoting a comment, an invitation that was not delivered,
    // and a claim on the mention's mail
    let catalog = InMemoryNoticeCatalog::new(InMemoryTombstones::new());
    let role_changed = crate::suite::a_summary("account_bo", 1_000, 1, false);
    let mentioned = NoticeSummary {
        about: About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
            quote: Some(Quote {
                passage: Some("It was a dark night".to_owned()),
                said: vec![
                    Quoted::Text("see ".to_owned()),
                    Quoted::Account(AccountId::from("account_bo")),
                    Quoted::Guest(Some("Cy".to_owned())),
                ],
            }),
        },
        channels: Channels::from([Channel::Bell, Channel::Mail]),
        ..crate::suite::a_summary("account_bo", 2_000, 2, false)
    };
    let not_delivered = NoticeSummary {
        about: About::NotDelivered {
            to: Undelivered::Address(EmailAddress::new("cy@example.com").expect("a plain address")),
            about: Box::new(About::Invited {
                into: InvitedInto::Project {
                    project: ProjectLink::from("project_1"),
                    role: Role::Reader,
                },
                invitation: InvitationLink::from("invitation_1"),
                token: "token".to_owned(),
                by: Some(AccountId::from("account_bo")),
                for_account: false,
            }),
        },
        ..crate::suite::a_summary("account_bo", 3_000, 1, false)
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&role_changed, &mentioned, &not_delivered] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    catalog
        .remember_claim(
            &mut transaction,
            &mentioned.id,
            Channel::Mail,
            clock::at(2_500),
        )
        .await
        .expect("claiming should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryNoticeCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the notices are listed as they were, the newest first
    assert_eq!(
        begun_anew
            .open_for(&AccountId::from("account_bo"), Channel::Bell, 10)
            .await
            .expect("listing should succeed"),
        vec![not_delivered, mentioned.clone(), role_changed]
    );
    // and: the claim is held as it was
    assert_eq!(
        begun_anew
            .claimed_before(clock::at(9_000), 10)
            .await
            .expect("finding should succeed"),
        vec![(mentioned.id, Channel::Mail)]
    );
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_claim_on_no_notice_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryNoticeCatalog::new(InMemoryTombstones::new());

    // when: a claim on something that is no notice is put back
    let put_back = catalog.put_back(json!({
        "notices": [],
        "claims": [{
            "notice": "nothing",
            "channel": "Mail",
            "claimed_at": "1970-01-01T00:16:40Z"
        }]
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
