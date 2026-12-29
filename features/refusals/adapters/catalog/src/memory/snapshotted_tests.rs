use messaging::{ListenerName, Message, RoutingKey};
use refusals_core::{GivenUp, RefusalCatalog, RefusalFilter, RefusalId, RefusalsSummary};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryRefusalCatalog;

fn given_up(listener: &str, occurred: i64) -> GivenUp {
    GivenUp {
        listener: ListenerName::parse(listener).expect("a plain name is fine"),
        message: Message::opening(
            RoutingKey::parse("idea.captured").expect("a plain key is fine"),
            json!({ "idea": "idea_1" }),
            clock::at(occurred),
        ),
        attempts: 5,
        why: "it refused five times".to_owned(),
        at: clock::at(occurred + 1),
    }
}

#[tokio::test]
async fn the_refusals_put_back_are_found_as_they_were() {
    // given: two refusals kept, one of them acknowledged
    let catalog = InMemoryRefusalCatalog::new();
    let (acknowledged, newest) = (
        RefusalId::generate(clock::at(1_001)),
        RefusalId::generate(clock::at(2_001)),
    );
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .keep(
            &mut transaction,
            acknowledged,
            &given_up("catalogue-idea", 1_000),
        )
        .await
        .expect("keeping should succeed");
    catalog
        .keep(&mut transaction, newest, &given_up("remember-roles", 2_000))
        .await
        .expect("keeping should succeed");
    catalog
        .acknowledge(&mut transaction, acknowledged, clock::at(3_000))
        .await
        .expect("acknowledging should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryRefusalCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the same refusals are found, whole
    let everything = RefusalFilter {
        listener: None,
        acknowledged_too: true,
    };
    let found = begun_anew
        .found(&everything, clock::at(3_000), 10)
        .await
        .expect("finding should succeed");
    assert_eq!(found.matching, 2);
    assert_eq!(
        found,
        catalog
            .found(&everything, clock::at(3_000), 10)
            .await
            .expect("finding should succeed")
    );
    // and: only the newest is left to acknowledge
    assert_eq!(
        begun_anew
            .summary()
            .await
            .expect("summing up should succeed"),
        RefusalsSummary {
            any: true,
            newest_not_acknowledged: Some(newest),
        }
    );
    // and: it holds what the catalog held
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_refusals_is_unreadable() {
    // given: a refusal catalog
    let catalog = InMemoryRefusalCatalog::new();

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
