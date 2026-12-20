use outline_contract::{AttachmentDTO, OutlineEventDTO};

use crate::outline::model::{Attachment, Outline, OutlineId, Section, SectionId, Sections};
use crate::scenes::model::SceneId;

fn a_section(id: &str, parent: Option<&str>) -> Section {
    Section {
        section: SectionId::from(id.to_owned()),
        parent: parent.map(|parent| SectionId::from(parent.to_owned())),
        title: id.to_owned(),
        attachments: Vec::new(),
    }
}

fn an_outline(sections: Vec<Section>) -> Outline {
    Outline {
        id: OutlineId::from("outline_1".to_owned()),
        version: 7,
        sections: Sections::of(sections),
    }
}

fn shape(outline: &Outline) -> Vec<String> {
    outline
        .sections
        .placed()
        .into_iter()
        .map(|placed| match &placed.parent {
            None => placed.section.to_string(),
            Some(parent) => format!("{} in {parent}", placed.section),
        })
        .collect()
}

fn a_book() -> Outline {
    an_outline(vec![
        a_section("one", None),
        a_section("one_a", Some("one")),
        a_section("one_b", Some("one")),
        a_section("one_c", Some("one")),
        a_section("two", None),
    ])
}

fn titled(outline: &Outline, section: &str) -> String {
    outline
        .sections
        .title_of(&SectionId::from(section.to_owned()))
        .cloned()
        .unwrap_or_default()
}

fn attached(outline: &Outline, section: &str) -> Vec<Attachment> {
    outline
        .sections
        .attachments_in(&SectionId::from(section.to_owned()))
        .to_vec()
}

fn a_scene(id: &str) -> Attachment {
    Attachment::Scene(SceneId::from(id.to_owned()))
}

fn with_scenes(mut outline: Outline, section: &str, scenes: &[&str]) -> Outline {
    let to = SectionId::from(section.to_owned());
    for scene in scenes.iter().rev() {
        outline
            .sections
            .attach(a_scene(scene), &to, None)
            .expect("the section is there");
    }

    outline
}

fn scene(id: &str) -> AttachmentDTO {
    AttachmentDTO::Scene { id: id.to_owned() }
}

#[test]
fn a_section_added_after_another_lands_beside_it_and_the_version_moves_on() {
    // when: a section is added after another
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionAdded {
            section: "one_ab".to_owned(),
            under: Some("one".to_owned()),
            after: Some("one_a".to_owned()),
            title: "Between".to_owned(),
        })
        .expect("its place is known");

    // then: it lies right after that one under the same parent, titled as added
    assert_eq!(
        shape(&outline),
        vec![
            "one",
            "one_a in one",
            "one_ab in one",
            "one_b in one",
            "one_c in one",
            "two"
        ]
    );
    assert_eq!(titled(&outline, "one_ab"), "Between");
    // and: the outline is a version further
    assert_eq!(outline.version, 8);
}

#[test]
fn a_section_retitled_keeps_its_place() {
    // when: a section is retitled
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionRetitled {
            section: "one_b".to_owned(),
            title: "The middle".to_owned(),
        })
        .expect("the section is there");

    // then: it carries the new title where it was
    assert_eq!(titled(&outline, "one_b"), "The middle");
    assert_eq!(shape(&outline), shape(&a_book()));
}

#[test]
fn a_section_moved_takes_what_is_inside_it_along() {
    // when: a section with sections inside is moved after the next
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionMoved {
            section: "one".to_owned(),
            under: None,
            after: Some("two".to_owned()),
        })
        .expect("its place is known");

    // then: what was inside it moved along
    assert_eq!(
        shape(&outline),
        vec!["two", "one", "one_a in one", "one_b in one", "one_c in one"]
    );
}

#[test]
fn a_section_promoted_adopts_the_siblings_after_it() {
    // when: a middle child is promoted
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionPromoted {
            section: "one_b".to_owned(),
        })
        .expect("it has a parent to step out of");

    // then: it follows its parent and holds the siblings that were after it
    assert_eq!(
        shape(&outline),
        vec!["one", "one_a in one", "one_b", "one_c in one_b", "two"]
    );
}

#[test]
fn a_section_demoted_goes_last_into_the_one_before_it() {
    // when: a section is demoted
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionDemoted {
            section: "two".to_owned(),
        })
        .expect("it has a section before it");

    // then: it is the last inside the one before it
    assert_eq!(
        shape(&outline),
        vec![
            "one",
            "one_a in one",
            "one_b in one",
            "one_c in one",
            "two in one"
        ]
    );
}

#[test]
fn a_section_removed_leaves_what_was_inside_it_in_its_place() {
    // when: a top section with sections inside is removed
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionRemoved {
            section: "one".to_owned(),
        })
        .expect("the section is there");

    // then: they take its place at the top
    assert_eq!(shape(&outline), vec!["one_a", "one_b", "one_c", "two"]);
}

#[test]
fn something_attached_leaves_where_it_was_and_lands_after_its_neighbour() {
    // given: a book with two scenes in one section and one in another
    let book = with_scenes(
        with_scenes(a_book(), "one_a", &["scene_1", "scene_2"]),
        "two",
        &["scene_3"],
    );

    // when: a scene of the first is attached after the one in the other
    let outline = book
        .taken_in(OutlineEventDTO::Attached {
            attachment: scene("scene_1"),
            to: "two".to_owned(),
            after: Some(scene("scene_3")),
        })
        .expect("the section is there");

    // then: it has left the first
    assert_eq!(attached(&outline, "one_a"), vec![a_scene("scene_2")]);
    // and: lies after its neighbour in the other
    assert_eq!(
        attached(&outline, "two"),
        vec![a_scene("scene_3"), a_scene("scene_1")]
    );
}

#[test]
fn something_detached_leaves_and_what_is_not_there_does_not_fit() {
    // given: a book with a scene attached
    let book = with_scenes(a_book(), "one", &["scene_1"]);

    // when: it is detached
    let outline = book
        .clone()
        .taken_in(OutlineEventDTO::Detached {
            attachment: scene("scene_1"),
            from: "one".to_owned(),
        })
        .expect("it is there");

    // then: it has left
    assert!(attached(&outline, "one").is_empty());
    // and: detaching a scene not there does not fit
    assert_eq!(
        book.taken_in(OutlineEventDTO::Detached {
            attachment: scene("scene_9"),
            from: "one".to_owned(),
        }),
        None
    );
}

#[test]
fn a_change_to_a_section_not_there_or_an_outline_started_or_discarded_does_not_fit() {
    // expect: a change to a section not there does not fit
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::SectionRemoved {
            section: "nowhere".to_owned(),
        }),
        None
    );
    // and: neither does a start nor a discarding of an open outline
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::Started {
            project: "project_1".to_owned()
        }),
        None
    );
    assert_eq!(a_book().taken_in(OutlineEventDTO::Discarded), None);
}
