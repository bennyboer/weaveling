use crate::ideas::model::IdeaId;
use crate::outline::model::{Attachment, Section, SectionId};
use crate::scenes::model::SceneId;

fn a_section(id: &str, parent: Option<&str>) -> Section {
    Section {
        id: SectionId::from(id.to_owned()),
        parent: parent.map(|parent| SectionId::from(parent.to_owned())),
        title: id.to_owned(),
        attachments: Vec::new(),
    }
}

fn ids(sections: &[Section]) -> Vec<String> {
    sections
        .iter()
        .map(|section| section.id.to_string())
        .collect()
}

#[test]
fn a_section_added_at_the_end_follows_the_last_one_at_the_top() {
    // given:
    let sections = vec![
        a_section("one", None),
        a_section("two", None),
        a_section("inside", Some("two")),
    ];

    // when:
    let last = crate::outline::project_outline::last_at_the_top(&sections);

    // then:
    assert_eq!(last, Some(SectionId::from("two".to_owned())));
}

#[test]
fn a_section_added_to_an_empty_outline_follows_nothing() {
    // expect:
    assert_eq!(crate::outline::project_outline::last_at_the_top(&[]), None);
}

#[test]
fn the_sections_under_a_parent_are_only_its_own_in_their_order() {
    // given:
    let sections = vec![
        a_section("one", None),
        a_section("first", Some("one")),
        a_section("deeper", Some("first")),
        a_section("second", Some("one")),
    ];
    let one = SectionId::from("one".to_owned());

    // when:
    let under = crate::outline::project_outline::under(sections, Some(&one));

    // then:
    assert_eq!(ids(&under), vec!["first", "second"]);
}

#[test]
fn the_sections_without_a_parent_are_those_at_the_top() {
    // given:
    let sections = vec![
        a_section("one", None),
        a_section("inside", Some("one")),
        a_section("two", None),
    ];

    // when:
    let under = crate::outline::project_outline::under(sections, None);

    // then:
    assert_eq!(ids(&under), vec!["one", "two"]);
}

#[test]
fn only_a_placed_scene_missing_from_those_known_is_unknown() {
    // given:
    let attached = vec![
        Attachment::Idea(IdeaId::from("idea_1".to_owned())),
        Attachment::Scene(SceneId::from("scene_1".to_owned())),
    ];

    // expect:
    assert!(crate::outline::project_outline::any_scene_unknown(
        &attached,
        &[]
    ));
    // and:
    assert!(!crate::outline::project_outline::any_scene_unknown(
        &attached[..1],
        &[]
    ));
}
