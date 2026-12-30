use std::ops::Deref;

use messaging::{ListenerName, Message, RoutingKey};
use refusals_core::{
    CatalogError, GivenUp, RETRIABLE_FOR, Refusal, RefusalCatalog, RefusalFilter, RefusalId,
    RefusalsSummary,
};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: RefusalCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Catalog> {
        Committing {
            catalog: self.catalog(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    transactions: &'a dyn Transactions,
}

impl<C: RefusalCatalog> Committing<'_, C> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub fn uncommitted(&self) -> &C {
        self.catalog
    }

    pub async fn keep(&self, refusal: RefusalId, given_up: &GivenUp) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep(transaction, refusal, given_up)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn take_back_all(
        &self,
        filter: &RefusalFilter,
        now: OffsetDateTime,
    ) -> Result<Vec<Refusal>, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let taken = self
                .catalog
                .take_back_all(transaction, filter, now)
                .await
                .map_err(Tried::Refused)?;

            Ok(taken)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn take_back(&self, refusal: RefusalId) -> Result<Option<Refusal>, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let taken = self
                .catalog
                .take_back(transaction, refusal)
                .await
                .map_err(Tried::Refused)?;

            Ok(taken)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn remember_rebuilt(
        &self,
        listener: &str,
        from: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_rebuilt(transaction, &crate::suite::a_listener(listener), from)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn let_go(&self, refusal: RefusalId) -> Result<bool, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let let_go = self
                .catalog
                .let_go(transaction, refusal)
                .await
                .map_err(Tried::Refused)?;

            Ok(let_go)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn let_go_settled(&self, filter: &RefusalFilter) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let let_go = self
                .catalog
                .let_go_settled(transaction, filter)
                .await
                .map_err(Tried::Refused)?;

            Ok(let_go)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn acknowledge(
        &self,
        refusal: RefusalId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .acknowledge(transaction, refusal, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_old(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_old(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(forgotten)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_unacknowledged(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            let deleted = self
                .catalog
                .forget_unacknowledged(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(deleted)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

impl<C> Deref for Committing<'_, C> {
    type Target = C;

    fn deref(&self) -> &C {
        self.catalog
    }
}

fn a_listener(named: &str) -> ListenerName {
    ListenerName::parse(named).expect("a plain name is fine")
}

fn a_message(routing: &str, occurred: i64) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a plain key is fine"),
        serde_json::json!({ "nothing": "much" }),
        clock::at(occurred),
    )
}

fn given_up(listener: &str, message: &Message) -> GivenUp {
    GivenUp {
        listener: a_listener(listener),
        message: message.clone(),
        attempts: 5,
        why: "it refused five times".to_string(),
        at: message.occurred_at + time::Duration::seconds(1),
    }
}

fn everything() -> RefusalFilter {
    RefusalFilter {
        listener: None,
        acknowledged_too: true,
    }
}

fn of_every_listener() -> RefusalFilter {
    RefusalFilter::default()
}

fn of(listener: &str) -> RefusalFilter {
    RefusalFilter {
        listener: Some(a_listener(listener)),
        acknowledged_too: false,
    }
}

fn ids(refusals: &[Refusal]) -> Vec<RefusalId> {
    refusals.iter().map(|refusal| refusal.id).collect()
}

async fn all(catalog: &Committing<'_, impl RefusalCatalog>) -> Vec<Refusal> {
    let mut all = catalog
        .found(&everything(), clock::at(0), i64::MAX)
        .await
        .expect("finding the refusals should succeed")
        .refusals;
    all.reverse();

    all
}

async fn refused(
    catalog: &Committing<'_, impl RefusalCatalog>,
    listener: &str,
    routing: &str,
    occurred: i64,
) -> Refusal {
    let message = a_message(routing, occurred);
    let given_up = given_up(listener, &message);
    catalog
        .keep(RefusalId::generate(given_up.at), &given_up)
        .await
        .expect("keeping should succeed");

    all(catalog)
        .await
        .into_iter()
        .find(|refusal| refusal.message.id == message.id)
        .expect("the message given up on is kept")
}

pub async fn a_message_given_up_on_is_kept_whole_with_why_and_when(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a listener gave up on a message
    let message = a_message("idea.captured", 1_000);

    let refusal = RefusalId::generate(clock::at(1_001));

    // when: it is kept
    catalog
        .keep(refusal, &given_up("catalogue-idea", &message))
        .await
        .expect("keeping should succeed");

    // then: the message comes back whole, with its id, listener, attempts, why and when
    let kept = all(catalog).await;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id, refusal);
    assert_eq!(kept[0].message, message);
    assert_eq!(kept[0].listener, a_listener("catalogue-idea"));
    assert_eq!(kept[0].attempts, 5);
    assert_eq!(kept[0].why, "it refused five times");
    assert_eq!(kept[0].given_up_at, clock::at(1_001));
    assert_eq!(kept[0].acknowledged_at, None);
}

pub async fn keeping_a_refusal_again_keeps_it_once_as_first_kept(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a kept refusal
    let message = a_message("idea.captured", 1_000);
    let refusal = RefusalId::generate(clock::at(1_001));
    catalog
        .keep(refusal, &given_up("catalogue-idea", &message))
        .await
        .expect("keeping should succeed");
    catalog
        .acknowledge(refusal, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");
    let first = all(catalog).await;

    // when: it is kept again, as a listener hearing it twice would
    catalog
        .keep(refusal, &given_up("note-feedback", &message))
        .await
        .expect("keeping again should succeed");

    // then: it is kept once, as it was first kept
    assert_eq!(
        all(catalog).await,
        first,
        "hearing the same refusal twice is not a second refusal"
    );
}

pub async fn refusals_are_found_newest_first_as_many_as_asked_for(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: three refusals
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let second = refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    let third = refused(catalog, "catalogue-idea", "idea.dropped", 1_020).await;

    // when: two are asked for
    let found = catalog
        .found(&of_every_listener(), clock::at(2_000), 2)
        .await
        .expect("finding the refusals should succeed");

    // then: the two newest come, the newest first
    assert_eq!(
        ids(&found.refusals),
        vec![third.id, second.id],
        "an operator looks at what failed last first"
    );
    assert_eq!(found.refusals[0], third);
    // and: all three are counted
    assert_eq!(found.matching, 3);
}

pub async fn refusals_are_found_by_listener_with_every_listener_counted(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two refusals of one listener and one of another
    let captured = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    refused(catalog, "note-feedback", "feedback.given", 1_010).await;
    let retitled = refused(catalog, "catalogue-idea", "idea.retitled", 1_020).await;

    // when: those of the first listener are asked for
    let found = catalog
        .found(&of("catalogue-idea"), clock::at(2_000), 20)
        .await
        .expect("finding the refusals should succeed");

    // then: only its own come and are counted
    assert_eq!(ids(&found.refusals), vec![retitled.id, captured.id]);
    assert_eq!(found.matching, 2);
    // and: every listener is counted, the most refused first, to pick another
    assert_eq!(
        found.listeners,
        vec![
            (a_listener("catalogue-idea"), 2),
            (a_listener("note-feedback"), 1)
        ]
    );
}

pub async fn acknowledged_refusals_are_found_only_when_asked_for(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two refusals, one of them acknowledged
    let open = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let acknowledged = refused(catalog, "note-feedback", "feedback.given", 1_010).await;
    catalog
        .acknowledge(acknowledged.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // when: the refusals are found
    let found = catalog
        .found(&of_every_listener(), clock::at(2_000), 20)
        .await
        .expect("finding the refusals should succeed");

    // then: the acknowledged one is neither shown nor counted
    assert_eq!(ids(&found.refusals), vec![open.id]);
    assert_eq!(found.matching, 1);
    assert_eq!(found.listeners, vec![(a_listener("catalogue-idea"), 1)]);

    // when: the acknowledged are asked for too
    let both = catalog
        .found(&everything(), clock::at(2_000), 20)
        .await
        .expect("finding the refusals should succeed");

    // then: both come and are counted
    assert_eq!(ids(&both.refusals), vec![acknowledged.id, open.id]);
    assert_eq!(both.matching, 2);
    assert_eq!(both.listeners.len(), 2);
}

pub async fn refusals_found_count_those_too_old_to_try_again(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a refusal whose message happened long ago and one whose message happened lately
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    refused(catalog, "catalogue-idea", "idea.retitled", 20_000).await;

    // when: they are found a month after the first
    let found = catalog
        .found(&of_every_listener(), clock::at(10_000) + RETRIABLE_FOR, 20)
        .await
        .expect("finding the refusals should succeed");

    // then: both match and one of them is too old
    assert_eq!(found.matching, 2);
    assert_eq!(
        found.too_old, 1,
        "trying all again leaves what is too old, so the operator is told how many stay"
    );
}

pub async fn refusals_found_count_those_a_rebuild_settled_apart_from_the_too_old(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two old refusals and a recent one of one listener, and an old one of another
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    refused(catalog, "catalogue-idea", "idea.retitled", 2_000).await;
    refused(catalog, "catalogue-idea", "idea.dropped", 20_000).await;
    refused(catalog, "catalogue-scene", "scene.captured", 1_000).await;
    // and: the first listener's list rebuilt from between its two old ones
    catalog
        .remember_rebuilt("catalogue-idea", clock::at(1_500))
        .await
        .expect("remembering should succeed");

    // when: they are found a month after the old ones
    let found = catalog
        .found(&of_every_listener(), clock::at(10_000) + RETRIABLE_FOR, 20)
        .await
        .expect("finding the refusals should succeed");

    // then: the first is settled, and the other two old ones are too old
    assert_eq!(found.matching, 4);
    assert_eq!(found.settled, 1);
    assert_eq!(
        found.too_old, 2,
        "a settled refusal is let go rather than acknowledged, so it is not counted twice"
    );
    // and: only the rebuilt listener tells when it was rebuilt
    assert_eq!(
        found.rebuilt_from,
        vec![(a_listener("catalogue-idea"), clock::at(1_500))]
    );
}

pub async fn a_later_rebuild_is_kept_over_an_earlier_one(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a refusal
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;

    // when: its list is told rebuilt after it, then before it
    catalog
        .remember_rebuilt("catalogue-idea", clock::at(2_000))
        .await
        .expect("remembering should succeed");
    catalog
        .remember_rebuilt("catalogue-idea", clock::at(500))
        .await
        .expect("remembering should succeed");

    // then: the later one holds, and the refusal is settled
    let found = catalog
        .found(&of_every_listener(), clock::at(3_000), 20)
        .await
        .expect("finding the refusals should succeed");
    assert_eq!(
        found.rebuilt_from,
        vec![(a_listener("catalogue-idea"), clock::at(2_000))]
    );
    assert_eq!(found.settled, 1);
}

pub async fn letting_go_forgets_one_only_if_a_rebuild_settled_it(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a refusal before a rebuild of its list and one after
    let settled = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let open = refused(catalog, "catalogue-idea", "idea.retitled", 3_000).await;
    catalog
        .remember_rebuilt("catalogue-idea", clock::at(2_000))
        .await
        .expect("remembering should succeed");

    // when: both are let go
    let let_go_settled = catalog
        .let_go(settled.id)
        .await
        .expect("letting go should succeed");
    let let_go_open = catalog
        .let_go(open.id)
        .await
        .expect("letting go should succeed");

    // then: only the settled one is gone
    assert!(let_go_settled);
    assert!(!let_go_open);
    assert_eq!(all(catalog).await, vec![open]);
}

pub async fn letting_all_go_forgets_the_settled_the_filter_matches(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two settled refusals of one listener, one acknowledged, and one open
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let acknowledged = refused(catalog, "catalogue-idea", "idea.retitled", 1_100).await;
    catalog
        .acknowledge(acknowledged.id, clock::at(1_200))
        .await
        .expect("acknowledging should succeed");
    let open = refused(catalog, "catalogue-idea", "idea.dropped", 3_000).await;
    // and: a settled one of another listener
    let other = refused(catalog, "catalogue-scene", "scene.captured", 1_000).await;
    catalog
        .remember_rebuilt("catalogue-idea", clock::at(2_000))
        .await
        .expect("remembering should succeed");
    catalog
        .remember_rebuilt("catalogue-scene", clock::at(2_000))
        .await
        .expect("remembering should succeed");

    // when: the first listener's are let go, the acknowledged left out
    let let_go = catalog
        .let_go_settled(&of("catalogue-idea"))
        .await
        .expect("letting go should succeed");

    // then: only its open settled one is gone
    assert_eq!(let_go, 1);
    assert_eq!(
        ids(&all(catalog).await),
        vec![other.id, acknowledged.id, open.id]
    );
}

pub async fn the_summary_says_whether_any_and_the_newest_not_acknowledged(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: no refusals
    // expect: the summary says there are none
    assert_eq!(
        catalog.summary().await.expect("summing up should succeed"),
        RefusalsSummary {
            any: false,
            newest_not_acknowledged: None,
        }
    );

    // given: two refusals, the newer acknowledged
    let older = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let newer = refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    catalog
        .acknowledge(newer.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // expect: the summary says there are some, the older the newest not acknowledged
    assert_eq!(
        catalog.summary().await.expect("summing up should succeed"),
        RefusalsSummary {
            any: true,
            newest_not_acknowledged: Some(older.id),
        }
    );

    // given: the older acknowledged too
    catalog
        .acknowledge(older.id, clock::at(1_600))
        .await
        .expect("acknowledging should succeed");

    // expect: the summary says there are some, but none to raise the alarm for
    assert_eq!(
        catalog.summary().await.expect("summing up should succeed"),
        RefusalsSummary {
            any: true,
            newest_not_acknowledged: None,
        }
    );
}

pub async fn acknowledging_again_keeps_the_first_moment(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: an acknowledged refusal
    let refusal = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    catalog
        .acknowledge(refusal.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // when: it is acknowledged again
    catalog
        .acknowledge(refusal.id, clock::at(1_900))
        .await
        .expect("acknowledging again should succeed");

    // then: it keeps when it was first seen
    assert_eq!(
        all(catalog).await[0].acknowledged_at,
        Some(clock::at(1_500))
    );
}

pub async fn taking_all_back_hands_over_what_the_filter_matches_oldest_first(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two refusals of one listener and one of another
    let captured = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let other = refused(catalog, "note-feedback", "feedback.given", 1_010).await;
    let retitled = refused(catalog, "catalogue-idea", "idea.retitled", 1_020).await;

    // when: all of the first listener are taken back
    let taken = catalog
        .take_back_all(&of("catalogue-idea"), clock::at(2_000))
        .await
        .expect("taking all back should succeed");

    // then: both come back whole, the oldest first
    assert_eq!(
        taken,
        vec![captured, retitled],
        "what was refused first is tried first, as it was meant to be"
    );
    // and: only the other listener's is kept
    assert_eq!(all(catalog).await, vec![other]);
}

pub async fn taking_all_back_leaves_what_is_too_old_and_the_acknowledged_unless_asked_for(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a refusal too old to try again, an acknowledged one and one neither
    let old = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let acknowledged = refused(catalog, "catalogue-idea", "idea.retitled", 20_000).await;
    catalog
        .acknowledge(acknowledged.id, clock::at(20_500))
        .await
        .expect("acknowledging should succeed");
    let neither = refused(catalog, "catalogue-idea", "idea.dropped", 21_000).await;
    let now = clock::at(10_000) + RETRIABLE_FOR;

    // when: all are taken back
    let taken = catalog
        .take_back_all(&of_every_listener(), now)
        .await
        .expect("taking all back should succeed");

    // then: only the one neither too old nor acknowledged comes
    assert_eq!(ids(&taken), vec![neither.id]);
    assert_eq!(ids(&all(catalog).await), vec![old.id, acknowledged.id]);

    // when: all are taken back, the acknowledged too
    let taken = catalog
        .take_back_all(&everything(), now)
        .await
        .expect("taking all back should succeed");

    // then: the acknowledged comes, the old one stays
    assert_eq!(ids(&taken), vec![acknowledged.id]);
    assert_eq!(
        ids(&all(catalog).await),
        vec![old.id],
        "a message this old may be about what is gone for good"
    );
}

pub async fn taking_one_back_leaves_the_others(catalog: &Committing<'_, impl RefusalCatalog>) {
    // given: two refusals, one acknowledged
    let captured = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let retitled = refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    catalog
        .acknowledge(captured.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // when: the acknowledged one is taken back
    let taken = catalog
        .take_back(captured.id)
        .await
        .expect("taking back should succeed");

    // then: it comes back, acknowledged or not
    assert_eq!(taken.map(|refusal| refusal.id), Some(captured.id));
    // and: the other is kept
    assert_eq!(all(catalog).await, vec![retitled]);
}

pub async fn taking_back_what_is_not_there_hands_over_nothing(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: a refusal taken back already
    let refusal = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    catalog
        .take_back(refusal.id)
        .await
        .expect("taking back should succeed");

    // when: it is taken back again
    let again = catalog
        .take_back(refusal.id)
        .await
        .expect("taking back again should succeed");

    // then: nothing comes, as two operators may try the same one at once
    assert_eq!(again, None);
}

pub async fn an_old_refusal_is_forgotten_whole_once_acknowledged_and_else_what_it_told(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two old refusals, one acknowledged, and a recent one
    let acknowledged = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    catalog
        .acknowledge(acknowledged.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");
    let open = refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    let recent = refused(catalog, "catalogue-idea", "idea.dropped", 5_000).await;

    // when: what happened before the recent one is forgotten
    let forgotten = catalog
        .forget_old(clock::at(4_000), 10)
        .await
        .expect("forgetting should succeed");

    // then: the acknowledged is gone, the open one lost only its payload
    assert_eq!(forgotten, 2);
    let kept = all(catalog).await;
    assert_eq!(ids(&kept), vec![open.id, recent.id]);
    assert_eq!(kept[0].message.payload, serde_json::Value::Null);
    assert_eq!(kept[0].why, open.why, "whoever reads it still learns why");
    // and: the recent one is kept whole
    assert_eq!(kept[1], recent);

    // when: it is forgotten again
    let again = catalog
        .forget_old(clock::at(4_000), 10)
        .await
        .expect("forgetting again should succeed");

    // then: nothing more is forgotten
    assert_eq!(again, 0);
}

pub async fn old_refusals_are_forgotten_at_most_so_many_of_each_kind(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two old acknowledged refusals and two old open ones
    for (routing, occurred) in [("idea.captured", 1_000), ("idea.retitled", 1_010)] {
        let refusal = refused(catalog, "catalogue-idea", routing, occurred).await;
        catalog
            .acknowledge(refusal.id, clock::at(1_500))
            .await
            .expect("acknowledging should succeed");
    }
    refused(catalog, "catalogue-idea", "idea.dropped", 1_020).await;
    refused(catalog, "catalogue-idea", "idea.restored", 1_030).await;

    // when: one of each kind is forgotten
    let forgotten = catalog
        .forget_old(clock::at(4_000), 1)
        .await
        .expect("forgetting should succeed");

    // then: one is deleted and one loses its payload
    assert_eq!(forgotten, 2);
    let kept = all(catalog).await;
    assert_eq!(kept.len(), 3);
    assert_eq!(
        kept.iter()
            .filter(|refusal| refusal.message.payload.is_null())
            .count(),
        1
    );
}

pub async fn an_unacknowledged_refusal_is_deleted_whole_once_old_enough(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two old refusals nobody acknowledged, an old acknowledged one and a recent one
    refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    let acknowledged = refused(catalog, "catalogue-idea", "idea.dropped", 1_020).await;
    catalog
        .acknowledge(acknowledged.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");
    let recent = refused(catalog, "catalogue-idea", "idea.restored", 5_000).await;

    // when: the unacknowledged that happened before the recent one are deleted, one at most
    let deleted = catalog
        .forget_unacknowledged(clock::at(4_000), 1)
        .await
        .expect("deleting should succeed");

    // then: one is gone
    assert_eq!(deleted, 1);
    assert_eq!(all(catalog).await.len(), 3);

    // when: the rest are deleted
    let deleted = catalog
        .forget_unacknowledged(clock::at(4_000), 10)
        .await
        .expect("deleting should succeed");

    // then: the other old unacknowledged one goes, why and all
    assert_eq!(deleted, 1);
    // and: the acknowledged one and the recent one stay
    let kept = all(catalog).await;
    assert_eq!(ids(&kept), vec![acknowledged.id, recent.id]);
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl RefusalCatalog>,
) {
    // given: two kept refusals
    let captured = refused(catalog, "catalogue-idea", "idea.captured", 1_000).await;
    let retitled = refused(catalog, "catalogue-idea", "idea.retitled", 1_010).await;
    // and: a transaction that keeps, takes back and acknowledges
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .keep(
            &mut transaction,
            RefusalId::generate(clock::at(1_021)),
            &given_up("note-feedback", &a_message("feedback.given", 1_020)),
        )
        .await
        .expect("keeping should succeed");
    uncommitted
        .take_back(&mut transaction, captured.id)
        .await
        .expect("taking back should succeed");
    uncommitted
        .acknowledge(&mut transaction, retitled.id, clock::at(1_500))
        .await
        .expect("acknowledging should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: the refusals are as they were
    assert_eq!(all(catalog).await, vec![captured, retitled]);
}

macro_rules! conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::suite::conformance_case!(
            $workbench,
            a_message_given_up_on_is_kept_whole_with_why_and_when
        );
        $crate::suite::conformance_case!(
            $workbench,
            keeping_a_refusal_again_keeps_it_once_as_first_kept
        );
        $crate::suite::conformance_case!(
            $workbench,
            refusals_are_found_newest_first_as_many_as_asked_for
        );
        $crate::suite::conformance_case!(
            $workbench,
            refusals_are_found_by_listener_with_every_listener_counted
        );
        $crate::suite::conformance_case!(
            $workbench,
            acknowledged_refusals_are_found_only_when_asked_for
        );
        $crate::suite::conformance_case!(
            $workbench,
            refusals_found_count_those_too_old_to_try_again
        );
        $crate::suite::conformance_case!(
            $workbench,
            refusals_found_count_those_a_rebuild_settled_apart_from_the_too_old
        );
        $crate::suite::conformance_case!($workbench, a_later_rebuild_is_kept_over_an_earlier_one);
        $crate::suite::conformance_case!(
            $workbench,
            letting_go_forgets_one_only_if_a_rebuild_settled_it
        );
        $crate::suite::conformance_case!(
            $workbench,
            letting_all_go_forgets_the_settled_the_filter_matches
        );
        $crate::suite::conformance_case!(
            $workbench,
            the_summary_says_whether_any_and_the_newest_not_acknowledged
        );
        $crate::suite::conformance_case!($workbench, acknowledging_again_keeps_the_first_moment);
        $crate::suite::conformance_case!(
            $workbench,
            taking_all_back_hands_over_what_the_filter_matches_oldest_first
        );
        $crate::suite::conformance_case!(
            $workbench,
            taking_all_back_leaves_what_is_too_old_and_the_acknowledged_unless_asked_for
        );
        $crate::suite::conformance_case!($workbench, taking_one_back_leaves_the_others);
        $crate::suite::conformance_case!(
            $workbench,
            taking_back_what_is_not_there_hands_over_nothing
        );
        $crate::suite::conformance_case!(
            $workbench,
            an_old_refusal_is_forgotten_whole_once_acknowledged_and_else_what_it_told
        );
        $crate::suite::conformance_case!(
            $workbench,
            old_refusals_are_forgotten_at_most_so_many_of_each_kind
        );
        $crate::suite::conformance_case!(
            $workbench,
            an_unacknowledged_refusal_is_deleted_whole_once_old_enough
        );
        $crate::suite::conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {conformance_case, conformance_tests};
