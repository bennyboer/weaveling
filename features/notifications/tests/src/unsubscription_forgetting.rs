use std::sync::Arc;

use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::InMemoryEventStore;
use notifications_catalog::{InMemoryAddressKeys, InMemoryKeptBlocks, InMemoryNoticeCatalog};
use notifications_core::{AddressKeys, NotificationsCore, UnsubscribeToken};
use time::{Duration, OffsetDateTime};
use transacting::InMemoryTransactions;

struct Forgetting {
    notifications: NotificationsCore,
    clock: Arc<FixedClock>,
    token: UnsubscribeToken,
}

impl Forgetting {
    fn on_day(&self, day: i64) {
        self.clock
            .set(OffsetDateTime::UNIX_EPOCH + Duration::days(day));
    }

    async fn unsubscribed_on(&self, day: i64) {
        self.on_day(day);
        self.notifications
            .unsubscribe(&self.token)
            .await
            .expect("unsubscribing should succeed");
    }

    async fn resubscribed_on(&self, day: i64) {
        self.on_day(day);
        self.notifications
            .resubscribe(&self.token)
            .await
            .expect("resubscribing should succeed");
    }

    async fn forgotten_on(&self, day: i64) -> usize {
        self.on_day(day);
        self.notifications
            .forget_old_unsubscriptions(100)
            .await
            .expect("forgetting should succeed")
    }

    async fn is_unsubscribed(&self) -> bool {
        self.notifications
            .is_unsubscribed(&ada())
            .await
            .expect("asking should succeed")
    }
}

fn ada() -> EmailAddress {
    EmailAddress::new("ada@example.com").expect("a valid address")
}

async fn a_workbench() -> Forgetting {
    let clock = Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH));
    let keys = Arc::new(InMemoryAddressKeys::new());
    let token = UnsubscribeToken::for_address(&ada(), &keys.key().await.expect("a key"));

    Forgetting {
        notifications: NotificationsCore::new(
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryEventStore::new()),
            Arc::new(InMemoryTransactions::new()),
            Arc::new(InMemoryNoticeCatalog::new()),
            Arc::new(InMemoryKeptBlocks::new()),
            clock.clone(),
            keys,
        ),
        clock,
        token,
    }
}

#[tokio::test]
async fn an_unsubscription_is_forgotten_90_days_after_it_was_resubscribed() {
    // given: Ada unsubscribed, and resubscribed on day 10
    let forgetting = a_workbench().await;
    forgetting.unsubscribed_on(0).await;
    forgetting.resubscribed_on(10).await;

    // expect: nothing is forgotten before 90 days have passed
    assert_eq!(forgetting.forgotten_on(99).await, 0);
    // and: her unsubscription is forgotten after them, once
    assert_eq!(forgetting.forgotten_on(101).await, 1);
    assert_eq!(forgetting.forgotten_on(102).await, 0);
    // and: she gets mail, and can unsubscribe again with the same link
    assert!(!forgetting.is_unsubscribed().await);
    forgetting.unsubscribed_on(103).await;
    assert!(forgetting.is_unsubscribed().await);
}

#[tokio::test]
async fn an_address_that_unsubscribed_again_is_never_forgotten() {
    // given: Ada resubscribed on day 10, and unsubscribed again on day 20
    let forgetting = a_workbench().await;
    forgetting.unsubscribed_on(0).await;
    forgetting.resubscribed_on(10).await;
    forgetting.unsubscribed_on(20).await;

    // expect: nothing is forgotten, however long after
    assert_eq!(forgetting.forgotten_on(500).await, 0);
    // and: she still gets no mail
    assert!(forgetting.is_unsubscribed().await);
}

#[tokio::test]
async fn the_90_days_count_from_the_last_time_an_address_resubscribed() {
    // given: Ada resubscribed on day 10, unsubscribed on day 20, and resubscribed on day 50
    let forgetting = a_workbench().await;
    forgetting.unsubscribed_on(0).await;
    forgetting.resubscribed_on(10).await;
    forgetting.unsubscribed_on(20).await;
    forgetting.resubscribed_on(50).await;

    // expect: nothing is forgotten 90 days after day 10
    assert_eq!(forgetting.forgotten_on(101).await, 0);
    // and: her unsubscription is forgotten 90 days after day 50
    assert_eq!(forgetting.forgotten_on(141).await, 1);
}

#[tokio::test]
async fn resubscribing_again_keeps_the_day_it_first_resubscribed() {
    // given: Ada resubscribed on day 10, and asked to resubscribe once more on day 60
    let forgetting = a_workbench().await;
    forgetting.unsubscribed_on(0).await;
    forgetting.resubscribed_on(10).await;
    forgetting.resubscribed_on(60).await;

    // expect: her unsubscription is forgotten 90 days after day 10
    assert_eq!(forgetting.forgotten_on(101).await, 1);
}
