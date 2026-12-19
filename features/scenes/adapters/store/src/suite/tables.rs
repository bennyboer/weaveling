use scenes_core::{IdeaLink, SceneStore, StoreError};

use super::Tables;
use crate::compaction::COMPACT_AFTER;

pub async fn an_update_is_one_row_and_never_rewrites_the_scene(bench: &impl Tables) {
    // given: a stored scene
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: an update is applied to it
    bench
        .committing()
        .apply(id, &super::a_paragraph("Then it began."))
        .await
        .expect("apply should succeed");

    // then: the snapshot stays and the update is one row after it
    assert_eq!(
        bench.rows().await,
        vec![true, false],
        "a snapshot from create, then one appended update — the scene itself is never rewritten"
    );
}

pub async fn a_tail_longer_than_we_keep_is_collapsed_into_a_snapshot(bench: &impl Tables) {
    // given: a store that keeps three updates
    let store_tables = bench.on_the_same_tables(3);
    let store = &bench.committing_to(&store_tables);
    // and: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: five updates are applied to it
    for nth in 0..5 {
        store
            .apply(id, &super::a_paragraph(&format!("Line {nth}.")))
            .await
            .expect("apply should succeed");
    }

    // then: fewer rows are left than were written
    let parts = bench.rows().await;
    assert!(
        parts.len() < 6,
        "six writes should not have left six rows: {parts:?}"
    );
    // and: they begin with a snapshot
    assert_eq!(
        parts.first(),
        Some(&true),
        "what remains must begin with a snapshot: {parts:?}"
    );
    // and: no prose is lost
    let found = store.load(id).await.expect("load should succeed");
    assert!(
        found.text().contains("The loom stood silent.") && found.text().contains("Line 4."),
        "compaction must not lose prose, got {:?}",
        found.text()
    );
}

pub async fn compacting_a_short_tail_does_nothing(bench: &impl Tables) {
    // given: a scene with one update
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    bench
        .committing()
        .apply(id, &super::a_paragraph("Then it began."))
        .await
        .expect("apply should succeed");

    // when: it is compacted
    let collapsed = bench.compact(id).await.expect("compacting should succeed");

    // then: nothing is collapsed
    assert!(!collapsed, "two rows are not worth collapsing");
    // and: both rows are left
    assert_eq!(bench.rows().await.len(), 2);
}

pub async fn compacting_a_scene_that_was_never_created_is_not_found(bench: &impl Tables) {
    // given: a scene never created
    let never_written = super::an_id(1_000);

    // when: it is compacted
    let refused = bench.compact(never_written).await;

    // then: it is not found
    assert!(
        matches!(refused, Err(StoreError::NotFound(missing)) if missing == never_written),
        "got {refused:?}"
    );
}

pub async fn an_update_nothing_can_read_writes_no_row(bench: &impl Tables) {
    // given: a stored scene
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: an unreadable update is applied to it
    let refused = bench.committing().apply(id, &[255, 255, 255, 255]).await;

    // then: it is refused
    assert!(
        matches!(refused, Err(StoreError::Unusable(_))),
        "got {refused:?}"
    );
    // and: only the snapshot is there
    assert_eq!(
        bench.rows().await,
        vec![true],
        "garbage must not reach the table, or every load would fail forever after"
    );
}

pub async fn an_update_for_a_scene_that_does_not_exist_writes_no_row(bench: &impl Tables) {
    // when: an update to a scene never created is applied
    let refused = bench
        .committing()
        .apply(super::an_id(1_000), &super::a_paragraph("Out of nowhere."))
        .await;

    // then: it is not found
    assert!(
        matches!(refused, Err(StoreError::NotFound(_))),
        "got {refused:?}"
    );
    // and: no row is written
    assert!(bench.rows().await.is_empty());
}

pub async fn deleting_a_scene_takes_its_updates_with_it(bench: &impl Tables) {
    // given: a scene with an update
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    bench
        .committing()
        .apply(id, &super::a_paragraph("Then it began."))
        .await
        .expect("apply should succeed");

    // when: it is deleted
    bench
        .committing()
        .delete(id)
        .await
        .expect("delete should succeed");

    // then: no scene is left
    assert_eq!(bench.count("SELECT count(*) FROM scenes").await, 0);
    // and: no row of it
    assert!(
        bench.rows().await.is_empty(),
        "the parts are the scene — leaving them would leave a scene that load cannot find"
    );
}

pub async fn a_scene_survives_being_reloaded_by_a_store_that_never_saw_the_writes(
    bench: &impl Tables,
) {
    // given: a scene with an update
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    bench
        .committing()
        .apply(id, &super::a_paragraph("Then it began."))
        .await
        .expect("apply should succeed");

    // when: another store on the same tables loads it
    let elsewhere_tables = bench.on_the_same_tables(COMPACT_AFTER);
    let elsewhere = &bench.committing_to(&elsewhere_tables);
    let found = elsewhere.load(id).await.expect("load should succeed");

    // then: all its prose comes back
    assert!(
        found.text().contains("The loom stood silent.") && found.text().contains("Then it began."),
        "prose has to come back out of the rows, not out of whoever wrote them, got {:?}",
        found.text()
    );
}

pub async fn deleting_a_scene_takes_its_links_with_it(bench: &impl Tables) {
    // given: a scene with a linked idea
    let id = super::an_id(1_000);
    bench
        .committing()
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");
    bench
        .committing()
        .link(id, &IdeaLink::from("idea_1"))
        .await
        .expect("link should succeed");

    // when: it is deleted
    bench
        .committing()
        .delete(id)
        .await
        .expect("delete should succeed");

    // then: no link is left
    let links = bench.count("SELECT count(*) FROM scene_ideas").await;
    assert_eq!(
        links, 0,
        "a link outliving its scene points at nothing, and nothing sweeps it later"
    );
}

pub async fn a_tail_exactly_as_long_as_we_keep_is_left_as_it_is(bench: &impl Tables) {
    // given: a store that keeps three updates
    let store_tables = bench.on_the_same_tables(3);
    let store = &bench.committing_to(&store_tables);
    // and: a stored scene
    let id = super::an_id(1_000);
    store
        .create(&super::a_scene(id, "The loom stood silent."))
        .await
        .expect("create should succeed");

    // when: three updates are applied to it
    for nth in 0..3 {
        store
            .apply(id, &super::a_paragraph(&format!("Line {nth}.")))
            .await
            .expect("apply should succeed");
    }

    // then: the snapshot and all three updates are left
    assert_eq!(
        bench.rows().await,
        vec![true, false, false, false],
        "keeping three updates means compacting on the fourth, not the third"
    );
}
