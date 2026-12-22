use std::sync::Arc;

use access::{HearsAccess, Role};
use axum::http::StatusCode;
use eventsourcing::{AccountId, Version};
use guests_contract::{ForWhomDTO, GuestInvitationDTO, MakeGuestInvitationsRequest};
use guests_messaging::WithdrawLinksOfMembersGoneListener;
use inbox::{InMemoryInbox, InboxedEffect};
use messaging::{Listener, Message, RoutingKey};
use serde_json::json;
use transacting::InMemoryTransactions;

use crate::support::{Guests, IssuingAnswer, an_invitation, guests, on};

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

/// Invites an address to a copy as an account; its link is mailed there.
async fn invited(guests: &Guests, account: &str, copy: &str, email: &str) {
    guests
        .as_(account)
        .post("/guests/invitations")
        .json(&MakeGuestInvitationsRequest {
            subject: on(copy),
            password: None,
            for_whom: ForWhomDTO::People {
                emails: vec![email.to_owned()],
                language: None,
                known: Vec::new(),
            },
        })
        .await
        .assert_status(StatusCode::CREATED);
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

/// The members telling, at a version, that an account left a project, or was removed from it.
fn told_at(key: &str, name: &str, project: &str, account: &str, version: u64) -> Message {
    Message::opening(
        RoutingKey::parse(key).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": name, "account": account },
            "aggregate": { "id": project, "kind": "members", "version": version },
            "agent": { "kind": "account", "id": account },
            "occurred_at": "2023-11-14T22:13:20Z",
        }),
        clock::at(1_700_000_000),
    )
}

/// The members telling that an account left a project, or was removed from it.
fn told(key: &str, name: &str, project: &str, account: &str) -> Message {
    told_at(key, name, project, account, 9)
}

/// The account's role in a project, as the members told the guests at a version; none once it left.
async fn role_told(
    guests: &Guests,
    project: &str,
    account: &str,
    version: u64,
    role: Option<Role>,
) {
    guests
        .core
        .remember_role(
            None,
            project,
            &AccountId::from(account),
            Version::of(version),
            role,
        )
        .await
        .expect("a role is remembered");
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

#[tokio::test]
async fn a_leaving_heard_after_joining_again_withdraws_only_the_links_shared_before_it() {
    // given: otto, an author of the loom project, sharing a link and mailing one to an address
    let guests = guests().await;
    role_told(
        &guests,
        "project_loom",
        "account_otto",
        2,
        Some(Role::Author),
    )
    .await;
    issued(&guests, "account_otto", "copy_loom", "Before leaving").await;
    invited(&guests, "account_otto", "copy_loom", "mia@example.org").await;
    // and: otto, who left and joined again, sharing another link and mailing another
    role_told(&guests, "project_loom", "account_otto", 4, None).await;
    role_told(
        &guests,
        "project_loom",
        "account_otto",
        6,
        Some(Role::Author),
    )
    .await;
    issued(&guests, "account_otto", "copy_loom", "After joining again").await;
    invited(&guests, "account_otto", "copy_loom", "lena@example.org").await;
    guests.settle().await;

    // when: his leaving is heard only now
    heard(
        &guests,
        &told_at(
            members_contract::LEFT,
            "LEFT",
            "project_loom",
            "account_otto",
            4,
        ),
    )
    .await;

    // then: the links shared before he left are withdrawn, and those shared after he joined again still work
    let mut links = links_on(&guests, "copy_loom").await;
    links.sort();
    assert_eq!(
        links,
        vec![
            ("After joining again".to_owned(), true),
            ("Before leaving".to_owned(), false),
            ("lena@example.org".to_owned(), true),
            ("mia@example.org".to_owned(), false),
        ]
    );
}
