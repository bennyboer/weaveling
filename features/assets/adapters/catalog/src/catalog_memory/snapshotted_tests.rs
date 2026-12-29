use assets_core::{
    AssetCatalog, AssetId, AssetSummary, Format, Held, Holders, Owner, Person, ProjectLink, Sorted,
};
use eventsourcing::{AccountId, Version};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAssetCatalog;

fn a_summary(owner: Owner, uploader: &str, total_size: u64) -> AssetSummary {
    AssetSummary {
        id: AssetId::generate(clock::at(1_000)),
        owner,
        uploader: Some(AccountId::from(uploader)),
        format: Format::Png,
        width: 640,
        height: 480,
        original_size: total_size / 2,
        total_size,
        uploaded_at: clock::at(2_000),
    }
}

#[tokio::test]
async fn the_catalog_put_back_holds_the_assets_and_names_it_held() {
    // given: two assets, a person named, a person forgotten and a project searched by its name
    let catalog = InMemoryAssetCatalog::new();
    let pictured = a_summary(
        Owner::Account(AccountId::from("account_ada")),
        "account_ada",
        300,
    );
    let drawn = a_summary(
        Owner::Project(ProjectLink::from("project_loom")),
        "account_bo",
        500,
    );
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for summary in [&pictured, &drawn] {
        catalog
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    let ada = Person {
        account: AccountId::from("account_ada"),
        name: "Ada".to_owned(),
        email: "ada@example.com".to_owned(),
    };
    catalog
        .remember_person(&mut transaction, &ada, Version::of(3))
        .await
        .expect("remembering a person should succeed");
    catalog
        .forget_person(
            &mut transaction,
            &AccountId::from("account_bo"),
            Version::of(4),
            clock::at(3_000),
        )
        .await
        .expect("forgetting a person should succeed");
    catalog
        .remember_project_search(
            &mut transaction,
            &ProjectLink::from("project_loom"),
            "The Loom",
        )
        .await
        .expect("remembering a project's name should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryAssetCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the assets, the person and the project's name are there as they were
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    let owned = begun_anew
        .owned_by(
            &mut transaction,
            &Owner::Project(ProjectLink::from("project_loom")),
            10,
        )
        .await
        .expect("listing should succeed");
    assert_eq!(owned, vec![drawn.id]);
    let people = begun_anew
        .people(
            &mut transaction,
            &[
                AccountId::from("account_ada"),
                AccountId::from("account_bo"),
            ],
        )
        .await
        .expect("reading people should succeed");
    assert_eq!(people, vec![ada]);
    let found = begun_anew
        .held_by(
            &mut transaction,
            Holders::Projects,
            Sorted::ById,
            None,
            Some("loom"),
            10,
        )
        .await
        .expect("listing holdings should succeed");
    assert_eq!(
        found,
        vec![Held {
            id: "project_loom".to_owned(),
            total: 500,
            name: None,
            email: None,
        }]
    );
    // and: it holds the same as the catalog it was taken from
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn an_asset_without_a_readable_id_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryAssetCatalog::new();

    // when: an asset whose id is no asset's id is put back
    let put_back = catalog.put_back(json!({
        "summaries": [{
            "id": "nonsense",
            "owner": { "Project": "project_loom" },
            "uploader": null,
            "format": "Png",
            "width": 1,
            "height": 1,
            "original_size": 1,
            "total_size": 1,
            "uploaded_at": "2026-01-01T00:00:00Z"
        }],
        "people": [],
        "project_searches": []
    }));

    // then: it is refused
    assert!(put_back.is_err());
}
