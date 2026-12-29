use readings_core::{
    AssetLink, Block, Contents, FigureSize, Part, ProjectLink, ReadingCopyContents, ReadingCopyId,
    Run, SceneLink, SectionLink,
};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryReadingCopyContents;

fn the_loom() -> Contents {
    Contents {
        project: ProjectLink::from("project_loom"),
        title: "The Loom".to_owned(),
        language: Some("en-GB".to_owned()),
        parts: vec![
            Part::Section {
                section: SectionLink::from("section_morning"),
                depth: 0,
                title: "Morning".to_owned(),
            },
            Part::Scene {
                scene: SceneLink::from("scene_harbour"),
                blocks: vec![
                    Block::Paragraph(vec![Run::plain("The boats came in.")]),
                    Block::Figure {
                        asset: AssetLink::from("asset_map"),
                        size: FigureSize::Full,
                        caption: "The harbour.".to_owned(),
                    },
                ],
            },
        ],
    }
}

fn another_work() -> Contents {
    Contents {
        project: ProjectLink::from("project_tide"),
        title: "The Tide".to_owned(),
        language: None,
        parts: vec![],
    }
}

#[tokio::test]
async fn the_contents_put_back_are_those_each_reading_copy_held() {
    // given: the contents of two reading copies kept
    let contents = InMemoryReadingCopyContents::new();
    let loom = ReadingCopyId::generate(clock::at(1_000));
    let tide = ReadingCopyId::generate(clock::at(2_000));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    contents
        .keep(&mut transaction, &loom, &the_loom())
        .await
        .expect("keeping should succeed");
    contents
        .keep(&mut transaction, &tide, &another_work())
        .await
        .expect("keeping should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into contents begun anew
    let begun_anew = InMemoryReadingCopyContents::new();
    begun_anew
        .put_back(contents.held())
        .expect("the contents read back what they wrote");

    // then: each reading copy holds what it held
    assert_eq!(
        begun_anew
            .contents_of(&loom)
            .await
            .expect("reading should succeed"),
        Some(the_loom())
    );
    assert_eq!(
        begun_anew
            .contents_of(&tide)
            .await
            .expect("reading should succeed"),
        Some(another_work())
    );

    // and: they write what they were given
    assert_eq!(begun_anew.held(), contents.held());
}

#[test]
fn a_reading_copy_that_is_no_id_is_unreadable() {
    // given: contents
    let contents = InMemoryReadingCopyContents::new();

    // when: contents of a reading copy that is no id are put back
    let put_back = contents.put_back(json!([{
        "copy": "not a copy",
        "project": "project_loom",
        "title": "The Loom",
        "language": null,
        "parts": []
    }]));

    // then: it is refused, naming what could not be read
    assert!(put_back.is_err_and(|unreadable| unreadable.why.contains("not a copy")));
}
