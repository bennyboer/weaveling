use crate::block_path::BlockPath;
use crate::id::FeedbackId;
use crate::link::{ReadingCopyLink, SceneLink, SectionLink};

/// What a piece of feedback is about: the thing it is given on, and where in it.
/// Each kind of thing brings its own places, so a place always belongs to the kind it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum About {
    ReadingCopy {
        reading_copy: ReadingCopyLink,
        place: ReadingCopyPlace,
    },
    /// A reply: given on another piece of feedback, whose thread it is in.
    Feedback { feedback: FeedbackId },
}

/// The thing feedback is given on, whatever place in it a piece is about.
/// Who may see feedback, and until when it may be given, follows from its subject.
/// A piece of feedback is a subject too: the replies to it are given on it, its thread.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Subject {
    ReadingCopy(ReadingCopyLink),
    Feedback(FeedbackId),
}

impl Subject {
    /// Whether it is a piece of feedback, holding the replies to it, rather than something of the work.
    pub fn is_feedback(&self) -> bool {
        matches!(self, Self::Feedback(_))
    }
}

/// Where in a reading copy a piece of feedback is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadingCopyPlace {
    /// A stretch of one block's text: the scene, the path to the block in it,
    /// the stretch as offsets in characters, and the text it quotes.
    Passage {
        scene: SceneLink,
        block_path: BlockPath,
        from: u32,
        to: u32,
        quote: String,
    },
    Scene(SceneLink),
    Section(SectionLink),
    Whole,
}

impl About {
    pub fn subject(&self) -> Subject {
        match self {
            Self::ReadingCopy { reading_copy, .. } => Subject::ReadingCopy(reading_copy.clone()),
            Self::Feedback { feedback } => Subject::Feedback(*feedback),
        }
    }

    /// The piece it replies to, the root of its thread; none for anything but a reply.
    pub fn replying_to(&self) -> Option<&FeedbackId> {
        match self {
            Self::Feedback { feedback, .. } => Some(feedback),
            Self::ReadingCopy { .. } => None,
        }
    }

    /// The text of the passage it is about; none for anything but a passage.
    pub fn passage(&self) -> Option<&str> {
        match self {
            Self::ReadingCopy {
                place: ReadingCopyPlace::Passage { quote, .. },
                ..
            } => Some(quote),
            Self::ReadingCopy { .. } | Self::Feedback { .. } => None,
        }
    }

    /// The scene it is about, on the scene itself or a passage in it; none for a section or the whole.
    pub fn in_scene(&self) -> Option<&SceneLink> {
        match self {
            Self::ReadingCopy { place, .. } => match place {
                ReadingCopyPlace::Passage { scene, .. } | ReadingCopyPlace::Scene(scene) => {
                    Some(scene)
                }
                ReadingCopyPlace::Section(_) | ReadingCopyPlace::Whole => None,
            },
            Self::Feedback { .. } => None,
        }
    }

    /// The section it is about itself; none for anything else, as a scene in it is told by `in_scene`.
    pub fn on_section(&self) -> Option<&SectionLink> {
        match self {
            Self::ReadingCopy {
                place: ReadingCopyPlace::Section(section),
                ..
            } => Some(section),
            Self::ReadingCopy { .. } | Self::Feedback { .. } => None,
        }
    }

    /// Whether it is about something: a passage lies in a block, holds at least one character, and quotes it.
    pub fn holds_something(&self) -> bool {
        match self {
            Self::ReadingCopy { place, .. } => place.holds_something(),
            Self::Feedback { .. } => true,
        }
    }

    /// Whether it quotes no more than may be kept.
    pub fn quotes_little_enough(&self) -> bool {
        match self {
            Self::ReadingCopy { place, .. } => place.quotes_little_enough(),
            Self::Feedback { .. } => true,
        }
    }

    /// Whether it lies no deeper in the text than a passage may.
    pub fn lies_shallow_enough(&self) -> bool {
        match self {
            Self::ReadingCopy { place, .. } => place.lies_shallow_enough(),
            Self::Feedback { .. } => true,
        }
    }
}

impl ReadingCopyPlace {
    pub const MAX_QUOTE_CHARS: usize = 10_000;

    fn quotes_little_enough(&self) -> bool {
        match self {
            Self::Passage { quote, .. } => quote.chars().count() <= Self::MAX_QUOTE_CHARS,
            Self::Scene(_) | Self::Section(_) | Self::Whole => true,
        }
    }

    fn lies_shallow_enough(&self) -> bool {
        match self {
            Self::Passage { block_path, .. } => block_path.indices().len() <= BlockPath::MAX_DEPTH,
            Self::Scene(_) | Self::Section(_) | Self::Whole => true,
        }
    }

    fn holds_something(&self) -> bool {
        match self {
            Self::Passage {
                block_path,
                from,
                to,
                quote,
                ..
            } => !block_path.is_empty() && from < to && !quote.trim().is_empty(),
            Self::Scene(_) | Self::Section(_) | Self::Whole => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(block_path: Vec<u32>, from: u32, to: u32, quote: &str) -> ReadingCopyPlace {
        ReadingCopyPlace::Passage {
            scene: SceneLink::from("scene_harbour"),
            block_path: BlockPath::new(block_path),
            from,
            to,
            quote: quote.to_owned(),
        }
    }

    fn in_a_copy(place: ReadingCopyPlace) -> About {
        About::ReadingCopy {
            reading_copy: ReadingCopyLink::from("copy_loom"),
            place,
        }
    }

    #[test]
    fn a_passage_lies_at_most_sixty_four_deep_and_quotes_at_most_ten_thousand_characters() {
        // expect: a passage as deep and as long as may be fits
        let longest = "a".repeat(10_000);
        let fitting = in_a_copy(passage(vec![0; 64], 0, 1, &longest));
        assert!(fitting.lies_shallow_enough() && fitting.quotes_little_enough());
        // and: one deeper does not lie shallow enough
        assert!(!in_a_copy(passage(vec![0; 65], 0, 1, "a")).lies_shallow_enough());
        // and: one quoting more does not quote little enough
        assert!(!in_a_copy(passage(vec![0], 0, 1, &format!("{longest}a"))).quotes_little_enough());
    }

    #[test]
    fn a_passage_holds_at_least_one_character_of_a_block_and_quotes_it() {
        // expect: a stretch of a block, quoted, holds something
        assert!(in_a_copy(passage(vec![0], 4, 9, "boats")).holds_something());
        assert!(in_a_copy(passage(vec![2, 0], 0, 1, "F")).holds_something());
        // and: no block, no characters, a stretch backwards or nothing quoted does not
        for empty in [
            passage(vec![], 4, 9, "boats"),
            passage(vec![0], 4, 4, "boats"),
            passage(vec![0], 9, 4, "boats"),
            passage(vec![0], 4, 9, "  "),
        ] {
            assert!(!in_a_copy(empty.clone()).holds_something(), "{empty:?}");
        }
        // and: a scene, a section or the whole copy always does
        for whole in [
            ReadingCopyPlace::Scene(SceneLink::from("scene_harbour")),
            ReadingCopyPlace::Section(SectionLink::from("section_morning")),
            ReadingCopyPlace::Whole,
        ] {
            assert!(in_a_copy(whole.clone()).holds_something(), "{whole:?}");
        }
    }

    #[test]
    fn feedback_anywhere_in_a_copy_is_given_on_that_copy() {
        // expect: the subject is the copy, wherever in it
        assert_eq!(
            in_a_copy(ReadingCopyPlace::Whole).subject(),
            Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
        );
    }
}
