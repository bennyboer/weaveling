use std::collections::BTreeSet;

use assets_core::{AssetId, AssetUse, AssetUses, Holder, Purpose, SceneLink};
use eventsourcing::{AccountId, Version};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAssetUses;

#[tokio::test]
async fn the_uses_put_back_are_kept_as_they_were() {
    // given: an account's picture, a scene's image, and a scene that uses nothing any more
    let uses = InMemoryAssetUses::new();
    let picture = AssetId::generate(clock::at(1_000));
    let image = AssetId::generate(clock::at(2_000));
    let ada = Holder::Account(AccountId::from("account_ada"));
    let opening = Holder::Scene(SceneLink::from("scene_opening"));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    uses.keep_uses(
        &mut transaction,
        Purpose::AccountPicture,
        &ada,
        &BTreeSet::from([picture]),
        Version::of(1),
        clock::at(3_000),
    )
    .await
    .expect("keeping should succeed");
    uses.keep_uses(
        &mut transaction,
        Purpose::SceneImage,
        &opening,
        &BTreeSet::from([image]),
        Version::of(2),
        clock::at(3_000),
    )
    .await
    .expect("keeping should succeed");
    uses.keep_uses(
        &mut transaction,
        Purpose::SceneImage,
        &Holder::Scene(SceneLink::from("scene_gone")),
        &BTreeSet::new(),
        Version::of(5),
        clock::at(4_000),
    )
    .await
    .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into uses begun anew
    let begun_anew = InMemoryAssetUses::new();
    begun_anew
        .put_back(uses.held())
        .expect("the uses read back what they wrote");

    // then: each asset is used as it was
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    let mut found = begun_anew
        .uses_of(&mut transaction, &[picture, image])
        .await
        .expect("reading should succeed");
    found.sort_by_key(|(asset, _)| *asset);
    assert_eq!(
        found,
        vec![
            (
                picture,
                AssetUse {
                    purpose: Purpose::AccountPicture,
                    by: ada,
                }
            ),
            (
                image,
                AssetUse {
                    purpose: Purpose::SceneImage,
                    by: opening,
                }
            ),
        ]
    );
    // and: they hold the same as the uses they were taken from
    assert_eq!(begun_anew.held(), uses.held());
}

#[test]
fn a_use_of_no_readable_asset_is_unreadable() {
    // given: uses
    let uses = InMemoryAssetUses::new();

    // when: a use of something that is no asset is put back
    let put_back = uses.put_back(json!([{
        "purpose": "SceneImage",
        "by": { "Scene": "scene_opening" },
        "version": 1,
        "assets": ["nonsense"],
        "gone_at": null
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
