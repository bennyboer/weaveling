use std::sync::Arc;

use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use notifications_catalog::{InMemoryAddressKeys, InMemoryKeptBlocks, InMemoryNoticeCatalog};
use notifications_core::{
    About, Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, GuestInvitationLink,
    InvitationLink, InvitedInto, KeptBlocks, NoticeCatalog, NoticeId, NotificationsCore, Person,
    ProjectLink, ReadingCopyLink, Recipient, Role, Sharable, Shared,
};
use time::OffsetDateTime;
use transacting::{InMemoryTransactions, Transactions};

const THE_LOOM: &str = "project_loom";
const THE_SHED: &str = "project_shed";

struct Bench {
    notifications: NotificationsCore,
    blocks: Arc<InMemoryKeptBlocks>,
    transactions: Arc<InMemoryTransactions>,
}

/// Notifications knowing bo by his address.
async fn a_workbench() -> Bench {
    let transactions = Arc::new(InMemoryTransactions::new());
    let catalog = Arc::new(InMemoryNoticeCatalog::new());
    let blocks = Arc::new(InMemoryKeptBlocks::new());
    let notifications = NotificationsCore::new(
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryEventStore::new()),
        Arc::new(InMemoryEventStore::new()),
        transactions.clone(),
        catalog.clone(),
        blocks.clone(),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        Arc::new(InMemoryAddressKeys::new()),
    );
    let mut transaction = transactions.begin().await.expect("beginning");
    catalog
        .remember_person(
            &mut transaction,
            &Person {
                account: AccountId::from("account_bo"),
                name: "Bo".to_owned(),
                email: crate::blocked_inviting::bos_address(),
            },
        )
        .await
        .expect("bo is remembered");
    transaction.finish().await.expect("committing");

    Bench {
        notifications,
        blocks,
        transactions,
    }
}

fn bos_address() -> EmailAddress {
    EmailAddress::new("bo@example.org").expect("an address is fine")
}

/// Bo blocking the project from inviting him.
async fn bo_blocks(bench: &Bench, project: &str) {
    let mut transaction = bench.transactions.begin().await.expect("beginning");
    bench
        .blocks
        .remember_blocked(
            &mut transaction,
            &BlockLink::from("block_1"),
            &Block {
                by: BlockedBy::Account(AccountId::from("account_bo")),
                subject: BlockedSubject::Project(ProjectLink::from(project)),
                from: BlockedFrom::Inviting,
            },
            Version::of(1),
        )
        .await
        .expect("the block is remembered");
    transaction.finish().await.expect("committing");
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
        forget_token: "the-forget-token".to_owned(),
        asks_password: false,
        by: Some(AccountId::from("account_ada")),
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
            About::NotDelivered {
                to: bos_address(),
                about: Box::new(invited),
            }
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
            About::NotDelivered {
                to: bos_address(),
                about: Box::new(shared),
            }
        )
    );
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
async fn an_invitation_bo_blocks_that_nobody_gave_reaches_nobody() {
    // given: bo blocking the loom from inviting him
    let bench = a_workbench().await;
    bo_blocks(&bench, THE_LOOM).await;

    // when: an invitation into the loom comes, given by nobody
    let noted = noted_for_bo(&bench, crate::blocked_inviting::invited_by(THE_LOOM, None)).await;

    // then: nothing is noted, for anyone
    assert_eq!(noted, None);
}
