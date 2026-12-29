use readings_core::{
    BookOutline, KnownBooks, OutlinedSection, ProjectLink, SceneLink, SectionLink,
};
use serde_json::json;
use snapshots::Snapshotted;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryKnownBooks;

fn the_sections() -> Vec<OutlinedSection> {
    vec![OutlinedSection {
        section: SectionLink::from("section_market"),
        depth: 1,
        title: "The market".to_owned(),
        scenes: vec![
            SceneLink::from("scene_stalls"),
            SceneLink::from("scene_fish"),
        ],
    }]
}

#[tokio::test]
async fn the_books_put_back_keep_their_outline_title_language_and_versions() {
    // given: a book with title, language and outline, and a book with only a title
    let books = InMemoryKnownBooks::new(InMemoryTombstones::new());
    let loom = ProjectLink::from("project_loom");
    let tide = ProjectLink::from("project_tide");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    books
        .keep_title(&mut transaction, &loom, "The Loom", 3)
        .await
        .expect("keeping should succeed");
    books
        .keep_language(&mut transaction, &loom, Some("en-GB"), 4)
        .await
        .expect("keeping should succeed");
    books
        .keep_outline(&mut transaction, &loom, &the_sections(), 5)
        .await
        .expect("keeping should succeed");
    books
        .keep_title(&mut transaction, &tide, "The Tide", 1)
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into books begun anew
    let begun_anew = InMemoryKnownBooks::new(InMemoryTombstones::new());
    begun_anew
        .put_back(books.held())
        .expect("the books read back what they wrote");

    // then: each book is outlined as it was
    assert_eq!(
        begun_anew
            .outline_of(&loom)
            .await
            .expect("reading should succeed"),
        Some(BookOutline {
            title: "The Loom".to_owned(),
            language: Some("en-GB".to_owned()),
            sections: the_sections(),
        })
    );
    assert_eq!(
        begun_anew
            .outline_of(&tide)
            .await
            .expect("reading should succeed"),
        Some(BookOutline {
            title: "The Tide".to_owned(),
            language: None,
            sections: vec![],
        })
    );

    // and: an older title is still not kept over the one put back
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert!(
        !begun_anew
            .keep_title(&mut transaction, &loom, "An older title", 2)
            .await
            .expect("keeping should succeed")
    );
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // and: they write what they were given
    assert_eq!(begun_anew.held(), books.held());
}

#[test]
fn what_is_not_a_list_of_books_is_unreadable() {
    // given: books
    let books = InMemoryKnownBooks::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = books.put_back(json!({ "project": "project_loom" }));

    // then: it is refused
    assert!(put_back.is_err());
}
