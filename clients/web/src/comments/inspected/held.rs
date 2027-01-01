use crate::comments::model::{Comment, LiveWorkPlace};
use crate::comments::piece_shown::SeenBy;
use crate::comments::service::Asked;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;

/// What the inspector looks at, whose comments it shows: a scene, on it or a passage in it, or a section itself.
#[derive(Clone)]
pub(super) enum Inspected {
    Scene(SceneId),
    Section(SectionId),
}

impl Inspected {
    /// Whether a piece is on what is inspected, as the comments asked for it finds it:
    /// on the scene or a passage in it, or on the section itself, in the live work or in a copy of it.
    pub(super) fn holds(&self, piece: &Comment) -> bool {
        match self {
            Self::Scene(scene) => piece.about.scene() == Some(scene),
            Self::Section(section) => piece.about.section() == Some(section),
        }
    }

    /// Which of the project's comments are asked for: on the scene and the passages in it, or on the section.
    pub(super) fn asked(&self, project: &ProjectId) -> Asked {
        match self {
            Self::Scene(scene) => Asked {
                scenes: vec![scene.clone()],
                ..Asked::in_project(project)
            },
            Self::Section(section) => Asked {
                sections: vec![section.clone()],
                ..Asked::in_project(project)
            },
        }
    }

    /// All of it, as a comment on the live work is begun on it.
    pub(super) fn as_a_whole(&self) -> LiveWorkPlace {
        match self {
            Self::Scene(scene) => LiveWorkPlace::Scene(scene.clone()),
            Self::Section(section) => LiveWorkPlace::Section(section.clone()),
        }
    }

    /// What is said where nothing was given on it.
    pub(super) fn none_yet(&self) -> &'static str {
        match self {
            Self::Scene(_) => "comments-none-on-scene",
            Self::Section(_) => "comments-none-on-section",
        }
    }

    /// What is said of a piece on all of it, rather than on a passage.
    pub(super) fn on_the_whole(&self) -> &'static str {
        match self {
            Self::Scene(_) => "comments-on-the-scene",
            Self::Section(_) => "comments-on-the-section",
        }
    }
}

/// The pieces shown: those seen by whoever is chosen, anyone where nobody is,
/// all of them while what is done is shown, else those not done.
pub(super) fn shown_among(
    given: &[Comment],
    showing_done: bool,
    seen_by: Option<SeenBy>,
) -> Vec<Comment> {
    given
        .iter()
        .filter(|piece| showing_done || !piece.done)
        .filter(|piece| seen_by.is_none_or(|seen_by| SeenBy::of(piece) == seen_by))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;
    use crate::comments::model::{About, CommentId, LiveWorkPlace, ReadingCopyPlace, Visibility};
    use crate::projects::model::ProjectId;
    use crate::readings::reading_copies::ReadingCopyId;

    fn on(place: ReadingCopyPlace) -> Comment {
        Comment {
            id: CommentId::from("piece".to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from("copy".to_owned()),
                place,
            },
            visibility: Visibility::Members,
            text: Vec::new(),
            draft: false,
            by_you: false,
            written_by: None,
            by_a_guest: false,
            written_at: OffsetDateTime::UNIX_EPOCH,
            submitted_at: Some(OffsetDateTime::UNIX_EPOCH),
            edited: false,
            done: false,
            replies: 0,
            erased: false,
            replied_to_by_others: false,
            in_the_trash: false,
        }
    }

    fn scene(id: &str) -> SceneId {
        SceneId::from(id.to_owned())
    }

    fn section(id: &str) -> SectionId {
        SectionId::from(id.to_owned())
    }

    fn passage_in(scene: SceneId) -> ReadingCopyPlace {
        ReadingCopyPlace::Passage {
            scene,
            block_path: vec![0],
            from: 0,
            to: 5,
            quote: "boats".to_owned(),
        }
    }

    fn given(id: &str, visibility: Visibility, done: bool) -> Comment {
        Comment {
            id: CommentId::from(id.to_owned()),
            visibility,
            done,
            ..on(ReadingCopyPlace::Whole)
        }
    }

    fn on_the_live_work(place: LiveWorkPlace) -> Comment {
        Comment {
            about: About::LiveWork {
                project: ProjectId::from("project_1".to_owned()),
                place,
            },
            ..on(ReadingCopyPlace::Whole)
        }
    }

    fn named(pieces: &[Comment]) -> Vec<String> {
        pieces.iter().map(|piece| piece.id.to_string()).collect()
    }

    #[test]
    fn what_is_done_is_shown_only_when_asked_for() {
        // given: a piece done and one not
        let given = [
            given("done", Visibility::Members, true),
            given("open", Visibility::Members, false),
        ];

        // expect: put away, only the one not done is shown
        assert_eq!(named(&shown_among(&given, false, None)), ["open"]);
        // and: shown, both are
        assert_eq!(named(&shown_among(&given, true, None)), ["done", "open"]);
    }

    #[test]
    fn the_pieces_shown_are_those_seen_by_whoever_is_chosen_in_the_order_given() {
        // given: pieces seen by the members, by the readers and by their writer alone, mixed
        let given = [
            given("members", Visibility::Members, false),
            given("private", Visibility::Private, false),
            given("readers", Visibility::Readers, false),
            given("also members", Visibility::Members, false),
        ];

        // expect: nobody chosen, all of them, as given
        assert_eq!(
            named(&shown_among(&given, false, None)),
            ["members", "private", "readers", "also members"]
        );
        // and: each choice, only those seen so
        assert_eq!(
            named(&shown_among(&given, false, Some(SeenBy::TheMembers))),
            ["members", "also members"]
        );
        assert_eq!(
            named(&shown_among(&given, false, Some(SeenBy::OnlyMe))),
            ["private"]
        );
        assert_eq!(
            named(&shown_among(&given, false, Some(SeenBy::TheReaders))),
            ["readers"]
        );
    }

    #[test]
    fn what_is_inspected_holds_the_live_work_there_as_it_holds_its_copies() {
        // given: a scene and a section inspected
        let on_scene = Inspected::Scene(scene("harbour"));
        let on_section = Inspected::Section(section("morning"));

        // expect: the scene holds the live work's comments on it and on a passage in it
        assert!(on_scene.holds(&on_the_live_work(LiveWorkPlace::Scene(scene("harbour")))));
        assert!(on_scene.holds(&on_the_live_work(LiveWorkPlace::Passage {
            scene: scene("harbour"),
            quote: "boats".to_owned(),
        })));
        assert!(!on_scene.holds(&on_the_live_work(LiveWorkPlace::Scene(scene("market")))));
        // and: the section holds the live work's comments on itself alone
        assert!(
            on_section.holds(&on_the_live_work(LiveWorkPlace::Section(section(
                "morning"
            ))))
        );
        assert!(
            !on_section.holds(&on_the_live_work(LiveWorkPlace::Section(section(
                "evening"
            ))))
        );
        assert!(!on_section.holds(&on_the_live_work(LiveWorkPlace::Scene(scene("harbour")))));
    }

    #[test]
    fn a_scene_holds_what_is_on_it_or_on_a_passage_in_it_and_nothing_else() {
        // given: a scene inspected
        let inspected = Inspected::Scene(scene("harbour"));

        // expect: it holds a piece on itself and on a passage in it
        assert!(inspected.holds(&on(ReadingCopyPlace::Scene(scene("harbour")))));
        assert!(inspected.holds(&on(passage_in(scene("harbour")))));
        // and: none on another scene, a passage there, a section or the whole copy
        assert!(!inspected.holds(&on(ReadingCopyPlace::Scene(scene("market")))));
        assert!(!inspected.holds(&on(passage_in(scene("market")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Section(section("morning")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Whole)));
    }

    #[test]
    fn a_section_holds_only_what_is_on_itself() {
        // given: a section inspected
        let inspected = Inspected::Section(section("morning"));

        // expect: it holds a piece on itself
        assert!(inspected.holds(&on(ReadingCopyPlace::Section(section("morning")))));
        // and: none on another section, on a scene or a passage, or on the whole copy
        assert!(!inspected.holds(&on(ReadingCopyPlace::Section(section("evening")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Scene(scene("harbour")))));
        assert!(!inspected.holds(&on(passage_in(scene("harbour")))));
        assert!(!inspected.holds(&on(ReadingCopyPlace::Whole)));
    }
}
