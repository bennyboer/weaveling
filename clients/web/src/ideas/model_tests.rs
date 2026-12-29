use crate::ideas::model::*;
use crate::projects::model::ProjectId;
use crate::shared::networking::working_copy::Told;
use live_contract::FrameDTO;

fn an_idea(title: &str) -> Idea {
    Idea {
        id: IdeaId::from("idea_1".to_owned()),
        version: 1,
        project: ProjectId::from("project_1".to_owned()),
        title: title.to_owned(),
    }
}

#[test]
fn an_idea_is_shown_by_its_title() {
    // expect: a titled idea shows its title
    assert_eq!(an_idea("The loom").shown_as(), "The loom");
}

#[test]
fn an_idea_without_a_title_is_shown_as_untitled() {
    // expect: an untitled idea shows as untitled
    assert_eq!(an_idea("").shown_as(), "Untitled");
}

mod told_about_tests {
    use serde_json::json;

    use super::*;

    fn a_frame(version: u64, event: serde_json::Value) -> FrameDTO {
        FrameDTO {
            of: Some("idea_1".to_owned()),
            version,
            at: None,
            event,
        }
    }

    fn held(version: u64) -> Idea {
        Idea {
            version,
            ..an_idea("The loom")
        }
    }

    fn told_about(held: Option<&Idea>, told: FrameDTO) -> Option<Told<Idea>> {
        crate::shared::networking::working_copy::told_about(
            held,
            told,
            crate::ideas::model::changed_by,
        )
    }

    #[test]
    fn a_retitle_that_follows_on_changes_the_idea_held() {
        // when: a retitle of the next version is told of a held idea
        let next = told_about(
            Some(&held(1)),
            a_frame(2, json!({ "name": "RETITLED", "title": "The weft" })),
        );

        // then: the idea is changed to the new title at that version
        assert_eq!(
            next,
            Some(Told::Changed(Idea {
                title: "The weft".to_owned(),
                ..held(2)
            }))
        );
    }

    #[test]
    fn a_capture_of_an_idea_not_held_is_the_idea_at_its_first_version() {
        // when: the capture of an idea not held is told
        let next = told_about(
            None,
            a_frame(
                1,
                json!({ "name": "CAPTURED", "project": "project_1", "title": "The loom" }),
            ),
        );

        // then: it is the idea as captured
        assert_eq!(next, Some(Told::Changed(held(1))));
    }

    #[test]
    fn a_discard_of_an_idea_held_or_not_lets_it_go() {
        // when: a discard is told of a held idea and of one not held
        let of_held = told_about(Some(&held(1)), a_frame(2, json!({ "name": "DISCARDED" })));
        let of_none = told_about(None, a_frame(2, json!({ "name": "DISCARDED" })));

        // then: both are discarded
        assert_eq!(of_held, Some(Told::Gone));
        assert_eq!(of_none, Some(Told::Gone));
    }

    #[test]
    fn an_idea_put_into_the_trash_held_or_not_lets_it_go() {
        // given: the trashing of an idea
        let trashed =
            json!({ "name": "TRASHED", "title": "The loom", "until": "2027-01-28T00:00:00Z" });

        // when: it is told of a held idea and of one not held
        let of_held = told_about(Some(&held(1)), a_frame(2, trashed.clone()));
        let of_none = told_about(None, a_frame(2, trashed));

        // then: both are let go
        assert_eq!(of_held, Some(Told::Gone));
        assert_eq!(of_none, Some(Told::Gone));
    }

    #[test]
    fn a_restored_idea_cannot_be_told_about_so_the_ideas_are_read_again() {
        // when: a restore is told of an idea not held
        let next = told_about(None, a_frame(3, json!({ "name": "RESTORED" })));

        // then: it cannot be made out from the event alone
        assert_eq!(next, None);
    }

    #[test]
    fn a_change_already_held_leaves_the_idea_unchanged() {
        // when: a change at the version held is told
        let next = told_about(
            Some(&held(3)),
            a_frame(3, json!({ "name": "RETITLED", "title": "The weft" })),
        );

        // then: the idea is unchanged
        assert_eq!(next, Some(Told::Unchanged));
    }

    #[test]
    fn an_idea_held_is_not_captured_twice() {
        // when: the capture of an idea held is told
        let next = told_about(
            Some(&held(1)),
            a_frame(
                1,
                json!({ "name": "CAPTURED", "project": "project_1", "title": "The loom" }),
            ),
        );

        // then: the idea is unchanged
        assert_eq!(next, Some(Told::Unchanged));
    }

    #[test]
    fn what_does_not_follow_on_from_what_is_held_cannot_be_told_about() {
        // given: changes that do not follow on from the idea held, or from none
        let further = json!({ "name": "RETITLED", "title": "The weft" });
        let captured = json!({ "name": "CAPTURED", "project": "project_1", "title": "The weft" });
        let cases = [
            (
                "a change further on than the next",
                Some(held(1)),
                a_frame(3, further.clone()),
            ),
            ("a retitle of an idea not held", None, a_frame(2, further)),
            (
                "a capture whose earlier changes were missed",
                None,
                a_frame(2, captured.clone()),
            ),
            (
                "a capture of a held idea further on",
                Some(held(1)),
                a_frame(2, captured),
            ),
            (
                "an event not known",
                Some(held(1)),
                a_frame(2, json!({ "name": "BRAIDED" })),
            ),
            (
                "a frame about no idea",
                Some(held(1)),
                FrameDTO {
                    of: None,
                    version: 2,
                    at: None,
                    event: json!({ "name": "DISCARDED" }),
                },
            ),
        ];

        // then: none of them can be made out
        for (case, held, told) in cases {
            assert_eq!(told_about(held.as_ref(), told), None, "{case}");
        }
    }
}

mod awaited_tests {
    use serde_json::json;

    use super::*;

    fn a_frame(version: u64, event: serde_json::Value) -> FrameDTO {
        FrameDTO {
            of: Some("idea_1".to_owned()),
            version,
            at: None,
            event,
        }
    }

    fn held(version: u64) -> Vec<(IdeaId, Idea)> {
        let idea = Idea {
            version,
            ..an_idea("The loom")
        };

        vec![(idea.id.clone(), idea)]
    }

    fn none_held() -> Vec<(IdeaId, Idea)> {
        Vec::new()
    }

    #[test]
    fn a_change_told_awaits_the_idea_held_at_least_at_its_version() {
        // when: a change is told
        let awaited = awaited(&a_frame(
            2,
            json!({ "name": "RETITLED", "title": "The weft" }),
        ))
        .expect("a retitle is awaited");

        // then: neither no idea nor the idea before it holds it
        assert!(!awaited.holds(&none_held()));
        assert!(
            !awaited.holds(&held(1)),
            "an answer read before the change is behind"
        );
        // and: the idea at its version does
        assert!(awaited.holds(&held(2)));
    }

    #[test]
    fn a_discard_told_awaits_the_idea_gone() {
        // when: a discard is told
        let awaited =
            awaited(&a_frame(2, json!({ "name": "DISCARDED" }))).expect("a discard is awaited");

        // then: the idea still held does not hold it
        assert!(!awaited.holds(&held(1)));
        // and: the idea gone does
        assert!(awaited.holds(&none_held()));
    }

    #[test]
    fn a_trashing_told_awaits_the_idea_gone() {
        // when: a trashing is told
        let awaited = awaited(&a_frame(
            2,
            json!({ "name": "TRASHED", "title": "The loom", "until": "2027-01-28T00:00:00Z" }),
        ))
        .expect("a trashing is awaited");

        // then: only the idea gone holds it
        assert!(!awaited.holds(&held(1)));
        assert!(awaited.holds(&none_held()));
    }

    #[test]
    fn a_restore_told_awaits_the_idea_back_at_its_version() {
        // when: a restore is told
        let awaited =
            awaited(&a_frame(3, json!({ "name": "RESTORED" }))).expect("a restore is awaited");

        // then: the ideas without it do not hold it
        assert!(!awaited.holds(&none_held()));
        // and: the idea back at its version does
        assert!(awaited.holds(&held(3)));
    }

    #[test]
    fn a_frame_that_names_nothing_awaits_nothing() {
        // given: a frame about no idea
        let nameless = FrameDTO {
            of: None,
            version: 2,
            at: None,
            event: json!({ "name": "DISCARDED" }),
        };

        // then: neither it nor an unknown event awaits anything
        assert_eq!(awaited(&nameless), None);
        assert_eq!(awaited(&a_frame(2, json!({ "name": "ARCHIVED" }))), None);
    }
}
