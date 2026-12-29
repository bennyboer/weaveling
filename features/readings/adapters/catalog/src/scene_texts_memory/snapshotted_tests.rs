use std::collections::HashMap;

use readings_core::{Block, KnownSceneTexts, Run, SceneLink};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownSceneTexts;

fn the_harbour() -> Vec<Block> {
    vec![
        Block::Heading {
            level: 2,
            runs: vec![Run::plain("At the harbour")],
        },
        Block::Paragraph(vec![Run::plain("The boats came in."), Run::Break]),
    ]
}

#[tokio::test]
async fn the_scene_texts_put_back_are_those_each_scene_held_at_its_version() {
    // given: the texts of two scenes kept
    let texts = InMemoryKnownSceneTexts::new(InMemoryTombstones::new());
    let harbour = SceneLink::from("scene_harbour");
    let market = SceneLink::from("scene_market");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    texts
        .keep(&mut transaction, &harbour, &the_harbour(), 4)
        .await
        .expect("keeping should succeed");
    texts
        .keep(&mut transaction, &market, &[Block::Rule], 1)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into texts begun anew
    let begun_anew = InMemoryKnownSceneTexts::new(InMemoryTombstones::new());
    begun_anew
        .put_back(texts.held())
        .expect("the texts read back what they wrote");

    // then: each scene holds its text
    assert_eq!(
        begun_anew
            .texts_of(&[harbour.clone(), market.clone()])
            .await
            .expect("reading should succeed"),
        HashMap::from([
            (harbour.clone(), the_harbour()),
            (market, vec![Block::Rule])
        ])
    );

    // and: an older text is still not kept over the one put back
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert!(
        !begun_anew
            .keep(&mut transaction, &harbour, &[Block::Rule], 3)
            .await
            .expect("keeping should succeed")
    );
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // and: they write what they were given
    assert_eq!(begun_anew.held(), texts.held());
}

#[test]
fn a_block_of_no_known_kind_is_unreadable() {
    // given: scene texts
    let texts = InMemoryKnownSceneTexts::new(InMemoryTombstones::new());

    // when: a scene with a block of no known kind is put back
    let put_back = texts.put_back(json!([{
        "scene": "scene_harbour",
        "blocks": [{ "kind": "painting" }],
        "version": 1
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
