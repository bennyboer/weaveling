use appearances_core::{
    AppearanceCatalog, AssetLink, IdeaLink, Place, ProjectLink, SceneLink, SectionLink, Subject,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAppearanceCatalog;

#[tokio::test]
async fn the_appearances_put_back_are_found_as_they_were() {
    // given: an idea appearing in a scene and a section of its project, and an asset told of
    let catalog = InMemoryAppearanceCatalog::new(InMemoryTombstones::new());
    let project = ProjectLink::from("project_1");
    let idea = Subject::Idea(IdeaLink::from("idea_1"));
    let asset = AssetLink::from("asset_1");
    let scene = Place::Scene(SceneLink::from("scene_1"));
    let section = Place::Section(SectionLink::from("section_1"));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .remember_project(&mut transaction, &idea, &project)
        .await
        .expect("remembering should succeed");
    for place in [&scene, &section] {
        catalog
            .remember_place_project(&mut transaction, place, &project)
            .await
            .expect("remembering should succeed");
        catalog
            .remember(&mut transaction, &idea, place, 1)
            .await
            .expect("remembering should succeed");
    }
    catalog
        .remember_assets(&mut transaction, &scene, std::slice::from_ref(&asset), 2)
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryAppearanceCatalog::new(InMemoryTombstones::new());
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: the idea is found where it appeared, in its project
    assert_eq!(
        begun_anew
            .places_of(&idea)
            .await
            .expect("finding should succeed"),
        vec![scene.clone(), section]
    );
    assert_eq!(
        begun_anew
            .project_of(&idea)
            .await
            .expect("finding should succeed"),
        Some(project)
    );
    // and: it holds what the catalog held, the asset and versions included
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn what_is_not_a_catalog_of_appearances_is_unreadable() {
    // given: an appearance catalog
    let catalog = InMemoryAppearanceCatalog::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = catalog.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
