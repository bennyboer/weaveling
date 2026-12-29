use async_trait::async_trait;
use guests_contract::{DELETED, GUEST_JOINED, GuestInvitationEventDTO, WITHDRAWN};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use notifications_core::{GuestInvitationLink, NotificationsCore, Subject};
use transactions::Transaction;

/// Forgets the notices about an invitation once it leads nowhere new: its person joined through it,
/// or it was withdrawn, or deleted with what it invited to.
pub struct ForgetNoticesOfEndedGuestInvitationListener {
    notifications: NotificationsCore,
}

impl ForgetNoticesOfEndedGuestInvitationListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for ForgetNoticesOfEndedGuestInvitationListener {
    const NAME: &'static str = "forget-notices-of-ended-guest-invitation";
    const LISTENS_TO: &'static [&'static str] = &[GUEST_JOINED, WITHDRAWN, DELETED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestInvitationEventDTO>(message)?;
        let (GuestInvitationEventDTO::GuestJoined { .. }
        | GuestInvitationEventDTO::Withdrawn
        | GuestInvitationEventDTO::Deleted) = told.event.body
        else {
            return Err("this tells of no invitation ended".into());
        };

        Ok(self
            .notifications
            .forget_notices_about(
                Some(transaction),
                &Subject::GuestInvitation(GuestInvitationLink::from(told.aggregate.id.as_str())),
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use notifications_core::{InMemoryKnownProjects, ProjectParts};
    use std::sync::Arc;

    use clock::FixedClock;
    use eventsourcing::{AccountId, Agent, InMemoryEventStore};
    use guests_contract::ISSUED;
    use inbox::{InMemoryInbox, Inboxed};
    use messaging::{Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_core::{
        About, AccountParts, AddressKey, InMemoryAccountPeople, NoticeId, ProjectLink,
        ReadingCopyLink, Recipient, Sharable, Shared,
    };
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use super::*;

    use notifications_core::NotificationStores;

    struct Bench {
        notifications: NotificationsCore,
        listener: Inboxed<ForgetNoticesOfEndedGuestInvitationListener>,
    }

    fn a_workbench() -> Bench {
        let tombstones = InMemoryTombstones::new();
        let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
        let transactions = Arc::new(InMemoryTransactions::new());
        let notifications = NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::new()),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: transactions.clone(),
                catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
            clock.clone(),
            AddressKey::drawn(),
        );

        Bench {
            listener: Inboxed::new(
                ForgetNoticesOfEndedGuestInvitationListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
        }
    }

    impl Bench {
        /// A listed notice of something shared with the account through the invitation.
        async fn shared_with(&self, account: &str, invitation: &str) -> NoticeId {
            let notice = self
                .notifications
                .note(
                    None,
                    Recipient::Account(AccountId::from(account)),
                    About::SharedWithYou {
                        project: ProjectLink::from("project_1"),
                        shared: Shared {
                            what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                            name: "Draft".to_owned(),
                            open_until: None,
                        },
                        invitation: GuestInvitationLink::from(invitation),
                        token: format!("token_of_{invitation}"),
                        forget_token: Some("forget_token".to_owned()),
                        asks_password: false,
                        by: Some(AccountId::from("account_ada")),
                        for_account: false,
                    },
                )
                .await
                .expect("noting should succeed")
                .expect("its project is not deleted");
            self.notifications
                .catalogue(None, &notice)
                .await
                .expect("cataloguing should succeed");

            notice
        }

        async fn is_there(&self, account: &str, notice: &NoticeId) -> bool {
            self.notifications
                .read(
                    &notice.to_string(),
                    &Agent::Account(AccountId::from(account)),
                )
                .await
                .is_ok()
        }
    }

    fn told(key: &str, invitation: &str, body: Value) -> Message {
        Message::opening(
            RoutingKey::parse(key).expect("a declared key"),
            json!({
                "event": body,
                "aggregate": { "id": invitation, "kind": "guest-invitation", "version": 2 },
                "agent": { "kind": "account", "id": "account_ada" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": { "project": "project_1" },
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn a_link_used_withdrawn_or_deleted_takes_its_notice_along_and_others_stay() {
        // given: each way an invitation ends
        for (key, ended) in [
            (
                GUEST_JOINED,
                json!({ "version": 0, "name": "GUEST_JOINED", "guest": "guest_1" }),
            ),
            (WITHDRAWN, json!({ "version": 0, "name": "WITHDRAWN" })),
            (DELETED, json!({ "version": 0, "name": "DELETED" })),
        ] {
            // and: bo told of invitation 1, cy of invitation 2
            let bench = a_workbench();
            let bo_s = bench.shared_with("account_bo", "guest_invitation_1").await;
            let cy_s = bench.shared_with("account_cy", "guest_invitation_2").await;

            // when: invitation 1 ends, told twice
            for _ in 0..2 {
                bench
                    .listener
                    .handle(&told(key, "guest_invitation_1", ended.clone()))
                    .await
                    .expect("messages come at least once");
            }

            // then: bo's notice is gone
            assert!(!bench.is_there("account_bo", &bo_s).await, "{key}");
            // and: cy's stays
            assert!(bench.is_there("account_cy", &cy_s).await, "{key}");
        }
    }

    #[tokio::test]
    async fn what_tells_no_end_belongs_among_the_refusals() {
        // given: bo told of invitation 1
        let bench = a_workbench();
        let notice = bench.shared_with("account_bo", "guest_invitation_1").await;

        // when: something that ends nothing is heard on a key it listens to
        let heard = bench
            .listener
            .handle(&told(
                WITHDRAWN,
                "guest_invitation_1",
                json!({ "version": 0, "name": "SOMETHING_ELSE" }),
            ))
            .await;

        // then: it is refused
        assert!(heard.is_err());
        // and: the notice stays
        assert!(bench.is_there("account_bo", &notice).await);
    }

    #[tokio::test]
    async fn only_an_invitation_ending_is_heard() {
        // given: the listener forgetting what was shared
        let listener = a_workbench().listener;

        // then: it hears each way an invitation ends
        for key in [GUEST_JOINED, WITHDRAWN, DELETED] {
            assert!(listener.hears(&RoutingKey::parse(key).expect("a declared key")));
        }
        // and: not one issued
        assert!(!listener.hears(&RoutingKey::parse(ISSUED).expect("a declared key")));
    }
}
