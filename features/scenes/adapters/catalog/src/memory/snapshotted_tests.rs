use scenes_core::{ProjectLink, SceneCatalog, SceneId, SceneSummary, SceneTitle};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemorySceneCatalog;

#[tokio::test]
async fn the_scenes_catalogued_put_back_read_as_they_were() {
    // given: a scene titled and opened, and one only remembered
    let catalog = InMemorySceneCatalog::new(InMemoryTombstones::new());
    let project = ProjectLink::from("project_1");
    let (titled, remembered) = (
        SceneId::generate(clock::at(1_000)),
        SceneId::generate(clock::at(2_000)),
    );
    let title = SceneTitle::new("The Loom").expect("a plain title is fine");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .retitle(&mut transaction, titled, &project, &title, 3)
        .await
        .expect("retitling should succeed");
    catalog
        .note_opening(&mut transaction, titled, &project, "The loom hums.", 5)
        .await
        .expect("noting should succeed");
    catalog
        .remember(&mut transaction, remembered, &project)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemorySceneCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: both scenes are listed as they were
    assert_eq!(
        begun_anew
            .in_project_after(&project, None, 10)
            .await
            .expect("listing should succeed"),
        vec![
            SceneSummary {
                id: titled,
                project: project.clone(),
                title,
                opening: "The loom hums.".to_owned(),
            },
            SceneSummary {
                id: remembered,
                project: project.clone(),
                title: SceneTitle::untitled(),
                opening: String::new(),
            },
        ]
    );
    // and: it holds what the catalog held, versions included
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_list_of_catalogued_scenes_is_unreadable() {
    // given: a scene catalog
    let catalog = InMemorySceneCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
