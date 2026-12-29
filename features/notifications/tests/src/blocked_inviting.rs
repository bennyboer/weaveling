use std::sync::Arc;

use clock::FixedClock;
use email::{AddressDigest, EmailAddress};
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    About, AccountParts, AddressKey, Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject,
    GuestInvitationLink, InMemoryAccountPeople, InvitationLink, InvitedInto, KnownBlocks, NoticeId,
    NotificationStores, NotificationsCore, Person, ProjectLink, ReadingCopyLink, Recipient, Role,
    Sharable, Shared, Undelivered,
};
use notifications_core::{InMemoryKnownProjects, ProjectParts};
use speech::Language;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

const THE_LOOM: &str = "project_loom";
const THE_SHED: &str = "project_shed";

struct Bench {
    notifications: NotificationsCore,
    blocks: Arc<InMemoryKnownBlocks>,
    transactions: Arc<InMemoryTransactions>,
    address_key: AddressKey,
}

/// Notifications knowing bo by his address.
async fn a_workbench() -> Bench {
    let tombstones = InMemoryTombstones::new();
    let transactions = Arc::new(InMemoryTransactions::new());
    let catalog = Arc::new(InMemoryNoticeCatalog::new(tombstones.clone()));
    let blocks = Arc::new(InMemoryKnownBlocks::new(tombstones.clone()));
    let address_key = AddressKey::drawn();
    let notifications = NotificationsCore::new(
        NotificationStores {
            notice_store: Arc::new(InMemoryEventStore::new()),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: transactions.clone(),
            catalog: catalog.clone(),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
            tombstones: Arc::new(tombstones.clone()),
        },
        blocks.clone(),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        address_key.clone(),
    );
    notifications
        .remember_person(
            None,
            &Person {
                account: AccountId::from("account_bo"),
                name: "Bo".to_owned(),
                email: crate::blocked_inviting::bos_address(),
            },
        )
        .await
        .expect("bo is remembered");

    Bench {
        notifications,
        blocks,
        transactions,
        address_key,
    }
}

fn lenas_address() -> EmailAddress {
    EmailAddress::new("lena@example.org").expect("an address is fine")
}

fn bos_address() -> EmailAddress {
    EmailAddress::new("bo@example.org").expect("an address is fine")
}

/// Bo blocking the project from inviting him.
async fn bo_blocks(bench: &Bench, project: &str) {
    crate::blocked_inviting::blocks(
        bench,
        BlockedBy::Account(AccountId::from("account_bo")),
        project,
    )
    .await;
}

/// An address blocking the project from inviting it, known by its digest alone.
async fn the_address_blocks(bench: &Bench, address: &EmailAddress, project: &str) {
    crate::blocked_inviting::blocks(
        bench,
        BlockedBy::Address(AddressDigest::of(address, &bench.address_key)),
        project,
    )
    .await;
}

async fn blocks(bench: &Bench, by: BlockedBy, project: &str) {
    let mut transaction = bench.transactions.begin().await.expect("beginning");
    bench
        .blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &Block {
                by,
                subject: BlockedSubject::Project(project.to_owned()),
                from: BlockedFrom::Inviting,
            },
            Version::of(1),
        )
        .await
        .expect("the block is remembered");
    transaction.finish().await.expect("committing");
}

async fn noted_for_lena(bench: &Bench, about: About) -> Option<NoticeId> {
    bench
        .notifications
        .note(
            None,
            Recipient::Address {
                email: lenas_address(),
                language: Language::English,
            },
            about,
        )
        .await
        .expect("noting should succeed")
}

fn invited_by(project: &str, by: Option<&str>) -> About {
    About::Invited {
        into: InvitedInto::Project {
            project: ProjectLink::from(project),
            role: Role::Author,
        },
        invitation: InvitationLink::from("invitation_1"),
        token: "the-token".to_owned(),
        by: by.map(AccountId::from),
        for_account: false,
    }
}

fn shared_by_ada(project: &str) -> About {
    About::SharedWithYou {
        project: ProjectLink::from(project),
        shared: Shared {
            what: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            name: "Draft".to_owned(),
            open_until: None,
        },
        invitation: GuestInvitationLink::from("guest_invitation_1"),
        token: "the-token".to_owned(),
        forget_token: Some("the-forget-token".to_owned()),
        asks_password: false,
        by: Some(AccountId::from("account_ada")),
        for_account: false,
    }
}

/// The same invitation, made for the account picked by its name, which has nobody to forget.
fn picked_by_name(about: About) -> About {
    match about {
        About::Invited {
            into,
            invitation,
            token,
            by,
            ..
        } => About::Invited {
            into,
            invitation,
            token,
            by,
            for_account: true,
        },
        About::SharedWithYou {
            project,
            shared,
            invitation,
            token,
            asks_password,
            by,
            ..
        } => About::SharedWithYou {
            project,
            shared,
            invitation,
            token,
            forget_token: None,
            asks_password,
            by,
            for_account: true,
        },
        other => other,
    }
}

async fn noted_for_bo(bench: &Bench, about: About) -> Option<NoticeId> {
    bench
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            about,
        )
        .await
        .expect("noting should succeed")
}

/// The notice as whom it is for reads it: whom it is for, and what it is about.
async fn read_by(bench: &Bench, notice: NoticeId, account: &str) -> (Recipient, About) {
    let standing = bench
        .notifications
        .read(
            &notice.to_string(),
            &Agent::Account(AccountId::from(account)),
        )
        .await
        .expect("the notice is theirs to read");

    (
        standing.state.recipient().clone(),
        standing.state.about().clone(),
    )
}

#[tokio::test]
async fn an_invitation_into_a_project_bo_blocks_reaches_the_inviter_as_not_delivered_to_his_address()
 {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: ada invites him into the loom
    let invited = crate::blocked_inviting::invited_by(THE_LOOM, Some("account_ada"));
    let noted = noted_for_bo(&bench, invited.clone())
        .await
        .expect("something is noted");

    // then: it is noted for ada alone, telling her it did not reach bo's address
    assert_eq!(
        read_by(&bench, noted, "account_ada").await,
        (
            Recipient::Account(AccountId::from("account_ada")),
            About::not_delivered(Undelivered::Address(bos_address()), invited)
        )
    );
}

#[tokio::test]
async fn what_a_project_bo_blocks_shares_with_him_reaches_its_sharer_as_not_delivered() {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: ada shares a reading copy of the loom with him
    let shared = crate::blocked_inviting::shared_by_ada(THE_LOOM);
    let noted = noted_for_bo(&bench, shared.clone())
        .await
        .expect("something is noted");

    // then: it is noted for ada alone, telling her it did not reach bo's address
    assert_eq!(
        read_by(&bench, noted, "account_ada").await,
        (
            Recipient::Account(AccountId::from("account_ada")),
            About::not_delivered(Undelivered::Address(bos_address()), shared)
        )
    );
}

#[tokio::test]
async fn bo_picked_by_his_name_reaches_the_inviter_as_not_delivered_to_him_never_to_his_address() {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: ada picks him by his name, inviting him into the loom and sharing a copy of it with him
    for picked in [
        crate::blocked_inviting::picked_by_name(crate::blocked_inviting::invited_by(
            THE_LOOM,
            Some("account_ada"),
        )),
        crate::blocked_inviting::picked_by_name(crate::blocked_inviting::shared_by_ada(THE_LOOM)),
    ] {
        let noted = noted_for_bo(&bench, picked.clone())
            .await
            .expect("something is noted");

        // then: it is noted for ada alone, telling her it did not reach bo's account, and nothing of his address
        assert_eq!(
            read_by(&bench, noted, "account_ada").await,
            (
                Recipient::Account(AccountId::from("account_ada")),
                About::not_delivered(Undelivered::Account(AccountId::from("account_bo")), picked)
            )
        );
    }
}

#[tokio::test]
async fn bo_is_still_invited_by_another_project_and_told_of_all_else_by_the_one_he_blocks() {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: ada invites him into the shed, and changes his role in the loom
    let into_the_shed = crate::blocked_inviting::invited_by(THE_SHED, Some("account_ada"));
    let invited = noted_for_bo(&bench, into_the_shed.clone())
        .await
        .expect("the invitation is noted");
    let role_changed = About::RoleChanged {
        project: ProjectLink::from(THE_LOOM),
        role: Role::Reader,
        by: Some(AccountId::from("account_ada")),
    };
    let changed = noted_for_bo(&bench, role_changed.clone())
        .await
        .expect("the change is noted");

    // then: both reach bo
    assert_eq!(
        read_by(&bench, invited, "account_bo").await,
        (
            Recipient::Account(AccountId::from("account_bo")),
            into_the_shed
        )
    );
    assert_eq!(
        read_by(&bench, changed, "account_bo").await,
        (
            Recipient::Account(AccountId::from("account_bo")),
            role_changed
        )
    );
}

#[tokio::test]
async fn an_invitation_into_a_project_an_address_blocks_reaches_the_inviter_as_not_delivered_to_it()
{
    // given: lena's address blocking the loom from inviting it
    let bench = a_workbench().await;
    the_address_blocks(&bench, &lenas_address(), THE_LOOM).await;

    // when: ada invites the address into the loom
    let invited = crate::blocked_inviting::invited_by(THE_LOOM, Some("account_ada"));
    let noted = noted_for_lena(&bench, invited.clone())
        .await
        .expect("something is noted");

    // then: it is noted for ada alone, telling her it did not reach lena's address
    assert_eq!(
        read_by(&bench, noted, "account_ada").await,
        (
            Recipient::Account(AccountId::from("account_ada")),
            About::not_delivered(Undelivered::Address(lenas_address()), invited)
        )
    );
}

#[tokio::test]
async fn an_address_blocking_a_project_is_still_shared_with_by_another() {
    // given: lena's address blocking the loom from inviting it
    let bench = a_workbench().await;
    the_address_blocks(&bench, &lenas_address(), THE_LOOM).await;

    // when: ada shares a reading copy of the shed with it
    let shared = crate::blocked_inviting::shared_by_ada(THE_SHED);
    let noted = noted_for_lena(&bench, shared.clone())
        .await
        .expect("the share is noted");

    // then: it is noted for lena's address, not told to ada as undelivered
    assert!(
        bench
            .notifications
            .read(
                &noted.to_string(),
                &Agent::Account(AccountId::from("account_ada"))
            )
            .await
            .is_err(),
        "a notice ada may read would be one telling her it was not delivered"
    );
}

#[tokio::test]
async fn what_a_project_shares_with_an_account_whose_address_blocks_it_reaches_the_sharer_as_not_delivered()
 {
    // given: bo's address blocking the loom from inviting it, as before he had an account
    let bench = a_workbench().await;
    the_address_blocks(&bench, &bos_address(), THE_LOOM).await;

    // when: ada shares a reading copy of the loom with bo
    let shared = crate::blocked_inviting::shared_by_ada(THE_LOOM);
    let noted = noted_for_bo(&bench, shared.clone())
        .await
        .expect("something is noted");

    // then: it is noted for ada alone, telling her it did not reach bo's address
    assert_eq!(
        read_by(&bench, noted, "account_ada").await,
        (
            Recipient::Account(AccountId::from("account_ada")),
            About::not_delivered(Undelivered::Address(bos_address()), shared)
        )
    );
}

#[tokio::test]
async fn an_invitation_bo_blocks_that_nobody_gave_reaches_nobody() {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: an invitation into the loom comes, given by nobody
    let noted = noted_for_bo(&bench, crate::blocked_inviting::invited_by(THE_LOOM, None)).await;

    // then: nothing is noted, for anyone
    assert_eq!(noted, None);
}
