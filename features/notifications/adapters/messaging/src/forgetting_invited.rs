use async_trait::async_trait;
use inbox::KeptHandler;
use invitations_contract::{ACCEPTED, DECLINED, InvitationEventDTO, RETIRED, WITHDRAWN};
use messaging::{Failure, Message};
use notifications_core::{InvitationLink, NotificationsCore, Subject};
use transactions::Transaction;

/// Forgets the notices about an invitation once its link leads nowhere new:
/// it was taken up, withdrawn, declined or retired.
pub struct ForgetNoticesOfEndedInvitationListener {
    notifications: NotificationsCore,
}

impl ForgetNoticesOfEndedInvitationListener {
    pub fn new(notifications: NotificationsCore) -> Self {
        Self { notifications }
    }
}

#[async_trait]
impl KeptHandler for ForgetNoticesOfEndedInvitationListener {
    const NAME: &'static str = "forget-notices-of-ended-invitation";
    const LISTENS_TO: &'static [&'static str] = &[ACCEPTED, WITHDRAWN, DECLINED, RETIRED];

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<InvitationEventDTO>(message)?;
        let (InvitationEventDTO::Accepted { .. }
        | InvitationEventDTO::Withdrawn
        | InvitationEventDTO::Declined { .. }
        | InvitationEventDTO::Retired) = told.event.body
        else {
            return Err("this tells of no invitation ended".into());
        };

        Ok(self
            .notifications
            .forget_notices_about(
                Some(transaction),
                &Subject::Invitation(InvitationLink::from(told.aggregate.id.as_str())),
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
    use inbox::{InMemoryInbox, Inboxed};
    use invitations_contract::ISSUED;
    use messaging::{Listener, RoutingKey};
    use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
    use notifications_core::{
        About, AccountParts, AddressKey, InMemoryAccountPeople, InvitedInto, NoticeId, ProjectLink,
        Recipient, Role,
    };
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use tombstones::InMemoryTombstones;
    use transactions::InMemoryTransactions;

    use super::*;

    use notifications_core::NotificationStores;

    struct Bench {
        notifications: NotificationsCore,
        listener: Inboxed<ForgetNoticesOfEndedInvitationListener>,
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
                ForgetNoticesOfEndedInvitationListener::new(notifications.clone()),
                transactions,
                Arc::new(InMemoryInbox::new(clock)),
            ),
            notifications,
        }
    }

    impl Bench {
        /// A listed notice of an invitation into project 1 for the account.
        async fn invited(&self, account: &str, invitation: &str) -> NoticeId {
            let notice = self
                .notifications
                .note(
                    None,
                    Recipient::Account(AccountId::from(account)),
                    About::Invited {
                        into: InvitedInto::Project {
                            project: ProjectLink::from("project_1"),
                            role: Role::Reader,
                        },
                        invitation: InvitationLink::from(invitation),
                        token: format!("token_of_{invitation}"),
                        by: Some(AccountId::from("account_ada")),
                        for_account: false,
                    },
                )
                .await
                .expect("noting should succeed")
                .expect("it is mailed, as every account starts");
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
                "aggregate": { "id": invitation, "kind": "invitation", "version": 2 },
                "agent": { "kind": "system" },
                "occurred_at": "1970-01-01T00:00:00Z",
                "context": {},
            }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    #[tokio::test]
    async fn an_invitation_taken_up_withdrawn_declined_or_retired_takes_its_notice_along() {
        // given: each way an invitation ends
        for (key, ended) in [
            (
                ACCEPTED,
                json!({ "version": 0, "name": "ACCEPTED", "scope": { "kind": "instance" } }),
            ),
            (WITHDRAWN, json!({ "version": 0, "name": "WITHDRAWN" })),
            (
                DECLINED,
                json!({ "version": 0, "name": "DECLINED", "reason": "turned-down" }),
            ),
            (RETIRED, json!({ "version": 0, "name": "RETIRED" })),
        ] {
            // and: bo told of invitation 1, cy of invitation 2
            let bench = a_workbench();
            let bo_s = bench.invited("account_bo", "invitation_1").await;
            let cy_s = bench.invited("account_cy", "invitation_2").await;

            // when: invitation 1 ends, told twice
            for _ in 0..2 {
                bench
                    .listener
                    .handle(&told(key, "invitation_1", ended.clone()))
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
    async fn only_an_invitation_ending_is_heard() {
        // given: the listener forgetting invitations
        let listener = a_workbench().listener;

        // then: it hears each way an invitation ends
        for key in [ACCEPTED, WITHDRAWN, DECLINED, RETIRED] {
            assert!(listener.hears(&RoutingKey::parse(key).expect("a declared key")));
        }
        // and: not one issued
        assert!(!listener.hears(&RoutingKey::parse(ISSUED).expect("a declared key")));
    }
}
