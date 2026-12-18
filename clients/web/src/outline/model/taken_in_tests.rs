use outline_contract::{AttachmentDTO, OutlineEventDTO};

use crate::outline::model::{Attachment, Outline, OutlineId, Section, SectionId};
use crate::scenes::model::SceneId;

fn a_section(id: &str, parent: Option<&str>) -> Section {
    Section {
        id: SectionId::from(id.to_owned()),
        parent: parent.map(|parent| SectionId::from(parent.to_owned())),
        title: id.to_owned(),
        attachments: Vec::new(),
    }
}

fn an_outline(sections: Vec<Section>) -> Outline {
    Outline {
        id: OutlineId::from("outline_1".to_owned()),
        version: 7,
        sections,
    }
}

fn shape(outline: &Outline) -> Vec<String> {
    outline
        .sections
        .iter()
        .map(|section| match &section.parent {
            None => section.id.to_string(),
            Some(parent) => format!("{} in {parent}", section.id),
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
    assert_eq!(outline.sections[2].title, "Between");
    // and: the outline is a version further
    assert_eq!(outline.version, 8);
}

#[test]
fn a_section_added_with_no_neighbour_comes_first_among_its_siblings() {
    // when: a section is added at the top with nothing before it
    let outline = a_book()
        .taken_in(OutlineEventDTO::SectionAdded {
            section: "zero".to_owned(),
            under: None,
            after: None,
            title: String::new(),
        })
        .expect("the top of the book is known");

    // then: it comes first
    assert_eq!(shape(&outline)[0], "zero");
}

#[test]
fn a_section_added_twice_or_beside_one_not_there_does_not_fit() {
    // given: a book
    let added = |section: &str, under: Option<&str>, after: Option<&str>| {
        a_book().taken_in(OutlineEventDTO::SectionAdded {
            section: section.to_owned(),
            under: under.map(str::to_owned),
            after: after.map(str::to_owned),
            title: String::new(),
        })
    };

    // expect: adding a section there already does not fit
    assert_eq!(added("two", None, None), None);
    // and: neither does adding one under a section not there nor after one not among its siblings
    assert_eq!(added("new", Some("nowhere"), None), None);
    assert_eq!(added("new", None, Some("one_a")), None);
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
    assert_eq!(outline.sections[2].title, "The middle");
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
fn a_section_moved_inside_itself_or_after_itself_does_not_fit() {
    // given: a book
    let moved = |under: Option<&str>, after: Option<&str>| {
        a_book().taken_in(OutlineEventDTO::SectionMoved {
            section: "one".to_owned(),
            under: under.map(str::to_owned),
            after: after.map(str::to_owned),
        })
    };

    // expect: moving a section under one inside it does not fit
    assert_eq!(moved(Some("one_a"), None), None);
    // and: neither does moving it after itself
    assert_eq!(moved(None, Some("one")), None);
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
fn a_section_with_nowhere_to_step_does_not_fit() {
    // expect: the first top section can neither be promoted
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::SectionPromoted {
            section: "one".to_owned()
        }),
        None
    );
    // and: nor demoted
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::SectionDemoted {
            section: "one".to_owned()
        }),
        None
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
fn a_section_removed_from_among_its_siblings_leaves_its_own_in_its_place_there() {
    // when: a middle child with children of its own is removed
    let outline = an_outline(vec![
        a_section("one", None),
        a_section("one_a", Some("one")),
        a_section("one_b", Some("one")),
        a_section("one_b_i", Some("one_b")),
        a_section("one_b_ii", Some("one_b")),
        a_section("one_c", Some("one")),
    ])
    .taken_in(OutlineEventDTO::SectionRemoved {
        section: "one_b".to_owned(),
    })
    .expect("the section is there");

    // then: its children take its place between its siblings
    assert_eq!(
        shape(&outline),
        vec![
            "one",
            "one_a in one",
            "one_b_i in one",
            "one_b_ii in one",
            "one_c in one"
        ]
    );
}

#[test]
fn something_attached_leaves_where_it_was_and_lands_after_its_neighbour() {
    // given: a book with two scenes in one section and one in another
    let mut book = a_book();
    book.sections[1].attachments = vec![
        Attachment::Scene(SceneId::from("scene_1".to_owned())),
        Attachment::Scene(SceneId::from("scene_2".to_owned())),
    ];
    book.sections[4].attachments = vec![Attachment::Scene(SceneId::from("scene_3".to_owned()))];

    // when: a scene of the first is attached after the one in the other
    let outline = book
        .taken_in(OutlineEventDTO::Attached {
            attachment: scene("scene_1"),
            to: "two".to_owned(),
            after: Some(scene("scene_3")),
        })
        .expect("the section is there");

    // then: it has left the first
    assert_eq!(
        outline.sections[1].attachments,
        vec![Attachment::Scene(SceneId::from("scene_2".to_owned()))]
    );
    // and: lies after its neighbour in the other
    assert_eq!(
        outline.sections[4].attachments,
        vec![
            Attachment::Scene(SceneId::from("scene_3".to_owned())),
            Attachment::Scene(SceneId::from("scene_1".to_owned())),
        ]
    );
}

#[test]
fn something_detached_leaves_and_what_is_not_there_does_not_fit() {
    // given: a book with a scene attached
    let mut book = a_book();
    book.sections[0].attachments = vec![Attachment::Scene(SceneId::from("scene_1".to_owned()))];

    // when: it is detached
    let outline = book
        .clone()
        .taken_in(OutlineEventDTO::Detached {
            attachment: scene("scene_1"),
            from: "one".to_owned(),
        })
        .expect("it is there");

    // then: it has left
    assert!(outline.sections[0].attachments.is_empty());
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
    // expect: retitling, removing or attaching to a section not there does not fit
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::SectionRetitled {
            section: "nowhere".to_owned(),
            title: String::new(),
        }),
        None
    );
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::SectionRemoved {
            section: "nowhere".to_owned(),
        }),
        None
    );
    assert_eq!(
        a_book().taken_in(OutlineEventDTO::Attached {
            attachment: scene("scene_1"),
            to: "nowhere".to_owned(),
            after: None,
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
