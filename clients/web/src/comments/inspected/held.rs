use crate::comments::model::{About, Comment, ReadingCopyPlace};
use crate::comments::service::Asked;
use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;

/// What the inspector looks at, whose comments it shows: a scene, on it or a passage in it, or a section itself.
#[derive(Clone)]
pub(super) enum Inspected {
    Scene(SceneId),
    Section(SectionId),
}

impl Inspected {
    /// Whether a piece is on what is inspected, as the comments asked for it finds it:
    /// on the scene or a passage in it, or on the section itself.
    pub(super) fn holds(&self, piece: &Comment) -> bool {
        let About::ReadingCopy { place, .. } = &piece.about;
        match (self, place) {
            (
                Self::Scene(scene),
                ReadingCopyPlace::Scene(on) | ReadingCopyPlace::Passage { scene: on, .. },
            ) => on == scene,
            (Self::Section(section), ReadingCopyPlace::Section(on)) => on == section,
            _ => false,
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

/// The pieces shown: all of them while what is done is shown, else those not done.
pub(super) fn shown_among(given: &[Comment], showing_done: bool) -> Vec<Comment> {
    given
        .iter()
        .filter(|piece| showing_done || !piece.done)
        .cloned()
        .collect()
}

/// The copies the pieces were given in, each once, in the order they first come.
pub(super) fn reading_copies_of(pieces: &[Comment]) -> Vec<ReadingCopyId> {
    let mut reading_copies: Vec<ReadingCopyId> = Vec::new();
    for piece in pieces {
        let About::ReadingCopy { reading_copy, .. } = &piece.about;
        if !reading_copies.contains(reading_copy) {
            reading_copies.push(reading_copy.clone());
        }
    }

    reading_copies
}

/// The pieces given in one copy.
pub(super) fn given_in(pieces: &[Comment], reading_copy: &ReadingCopyId) -> Vec<Comment> {
    pieces
        .iter()
        .filter(|piece| {
            let About::ReadingCopy {
                reading_copy: given_in,
                ..
            } = &piece.about;
            given_in == reading_copy
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;
    use crate::comments::model::{CommentId, Visibility};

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

    fn in_reading_copy(id: &str, reading_copy: &str, done: bool) -> Comment {
        Comment {
            id: CommentId::from(id.to_owned()),
            about: About::ReadingCopy {
                reading_copy: ReadingCopyId::from(reading_copy.to_owned()),
                place: ReadingCopyPlace::Whole,
            },
            done,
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
            in_reading_copy("done", "first", true),
            in_reading_copy("open", "first", false),
        ];

        // expect: put away, only the one not done is shown
        assert_eq!(named(&shown_among(&given, false)), ["open"]);
        // and: shown, both are
        assert_eq!(named(&shown_among(&given, true)), ["done", "open"]);
    }

    #[test]
    fn pieces_are_grouped_by_their_copies_in_the_order_the_copies_first_come() {
        // given: pieces in two copies, mixed
        let given = [
            in_reading_copy("a", "second", false),
            in_reading_copy("b", "first", false),
            in_reading_copy("c", "second", false),
        ];

        // when: the copies are told, and what was given in one
        let reading_copies = reading_copies_of(&given);
        let in_second = given_in(&given, &ReadingCopyId::from("second".to_owned()));

        // then: each copy comes once, where it first came
        assert_eq!(
            reading_copies
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["second", "first"]
        );
        // and: a copy holds only what was given in it
        assert_eq!(named(&in_second), ["a", "c"]);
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
