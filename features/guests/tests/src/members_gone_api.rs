use std::sync::Arc;

use guests_contract::{GuestInvitationDTO, MakeGuestInvitationsRequest};
use guests_messaging::WithdrawLinksOfMembersGoneListener;
use inbox::{InMemoryInbox, InboxedEffect};
use messaging::{Listener, Message, RoutingKey};
use serde_json::json;
use transacting::InMemoryTransactions;

use crate::support::{Guests, IssuingAnswer, an_invitation, guests};

/// Issues an invitation to a copy as an account, and answers its id.
async fn issued(guests: &Guests, account: &str, copy: &str, purpose: &str) -> String {
    let request: MakeGuestInvitationsRequest = an_invitation(copy, purpose);

    guests
        .as_(account)
        .post("/guests/invitations")
        .json(&request)
        .await
        .issued()
        .id
}

/// Each invitation to a copy by what it is for, and whether it still works, as ada finds them.
async fn links_on(guests: &Guests, copy: &str) -> Vec<(String, bool)> {
    guests
        .as_("account_ada")
        .get(&format!("/guests/invitations?subject=reading_copy:{copy}"))
        .await
        .json::<Vec<GuestInvitationDTO>>()
        .into_iter()
        .map(|link| (link.meant.named().to_owned(), link.withdrawn_at.is_none()))
        .collect()
}

/// The members telling that an account left a project, or was removed from it.
fn told(key: &str, name: &str, project: &str, account: &str) -> Message {
    Message::opening(
        RoutingKey::parse(key).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": name, "account": account },
            "aggregate": { "id": project, "kind": "members", "version": 9 },
            "agent": { "kind": "account", "id": account },
            "occurred_at": "2023-11-14T22:13:20Z",
        }),
        clock::at(1_700_000_000),
    )
}

/// Hears what the members tell, as the guests' listener does.
async fn heard(guests: &Guests, message: &Message) {
    let listener = InboxedEffect::new(
        WithdrawLinksOfMembersGoneListener::new(guests.core.clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(guests.clock.clone())),
    );
    assert!(listener.hears(&message.routing));
    listener
        .handle(message)
        .await
        .expect("a member gone is taken in");
    guests.settle().await;
}

#[tokio::test]
async fn a_member_who_left_has_the_links_they_shared_there_withdrawn_and_the_others_stay() {
    // given: otto, an author of the loom project, and ada, its owner, each sharing a link to the loom's copy
    let guests = guests().await;
    issued(&guests, "account_otto", "copy_loom", "Otto's group").await;
    issued(&guests, "account_ada", "copy_loom", "For Lena").await;
    guests.settle().await;

    // when: the members tell that otto left the project
    heard(
        &guests,
        &told(
            members_contract::LEFT,
            "LEFT",
            "project_loom",
            "account_otto",
        ),
    )
    .await;

    // then: his link is withdrawn, and ada's still works
    assert_eq!(
        links_on(&guests, "copy_loom").await,
        vec![
            ("For Lena".to_owned(), true),
            ("Otto's group".to_owned(), false),
        ]
    );
}

#[tokio::test]
async fn a_member_removed_from_one_project_keeps_the_links_they_shared_in_another() {
    // given: ada, sharing a link to a copy in the loom project and one in the shuttle project
    let guests = guests().await;
    issued(&guests, "account_ada", "copy_loom", "For Lena").await;
    issued(&guests, "account_ada", "copy_shuttle", "Shuttle readers").await;
    guests.settle().await;

    // when: the members tell that she was removed from the shuttle project
    heard(
        &guests,
        &told(
            members_contract::REMOVED,
            "REMOVED",
            "project_shuttle",
            "account_ada",
        ),
    )
    .await;

    // then: her shuttle link is withdrawn, and her loom link still works
    assert_eq!(
        links_on(&guests, "copy_shuttle").await,
        vec![("Shuttle readers".to_owned(), false)]
    );
    assert_eq!(
        links_on(&guests, "copy_loom").await,
        vec![("For Lena".to_owned(), true)]
    );
}
