/// What a comment says, in blocks and runs, and who is mentioned in it.
mod comment;

pub use comment::{CommentBlock, CommentRun, Who, to_comment_block, to_comment_run, to_who};

use std::collections::HashMap;

use feedback_contract::{
    AboutDTO, FeedbackDTO, FeedbackKindDTO, ListedGiverDTO, PendingDTO, ReadingCopyPlaceDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::outline::model::SectionId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::networking::http::ApiError;

crate::shared::ids::id! {
    /// Names a piece of feedback.
    FeedbackId
}

/// What a piece of feedback is about: the thing it is given on, and where in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum About {
    ReadingCopy {
        reading_copy: ReadingCopyId,
        place: ReadingCopyPlace,
    },
}

/// What a piece of feedback is: a comment, which the project sees,
/// or a remark an owner or an author leaves for every reader of the copy, guests too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FeedbackKind {
    #[default]
    Comment,
    Remark,
}

/// What a piece of feedback is, as the feedback tells it.
pub fn to_feedback_kind(dto: FeedbackKindDTO) -> FeedbackKind {
    match dto {
        FeedbackKindDTO::Comment => FeedbackKind::Comment,
        FeedbackKindDTO::Remark => FeedbackKind::Remark,
    }
}

/// Where in a reading copy a piece of feedback is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ReadingCopyPlace {
    Passage {
        scene: SceneId,
        block_path: Vec<u32>,
        from: u32,
        to: u32,
        quote: String,
    },
    Scene(SceneId),
    Section(SectionId),
    Whole,
}

/// Whoever gave feedback in a project: how the feedback names them when asked for theirs alone,
/// whether it is you, and their name where the feedback knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Giver {
    pub giver: String,
    pub by_you: bool,
    pub name: Option<String>,
    /// Whether the giver is a guest, rather than an account.
    pub a_guest: bool,
}

/// Whoever gave feedback, as the feedback lists them.
pub fn to_giver(dto: ListedGiverDTO) -> Giver {
    Giver {
        a_guest: dto.giver.starts_with("guest:"),
        giver: dto.giver,
        by_you: dto.by_you,
        name: dto.name,
    }
}

/// How much feedback given is not done yet in a project: on each scene, on it or a passage in it, and on each section itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub scenes: HashMap<SceneId, u32>,
    pub sections: HashMap<SectionId, u32>,
    /// All of it, on a whole copy too.
    pub total: u32,
}

/// How much feedback is not done yet, as the feedback counts it.
pub fn to_pending(dto: PendingDTO) -> Pending {
    Pending {
        scenes: dto
            .scenes
            .into_iter()
            .map(|(scene, count)| (SceneId::from(scene), count))
            .collect(),
        sections: dto
            .sections
            .into_iter()
            .map(|(section, count)| (SectionId::from(section), count))
            .collect(),
        total: dto.total,
    }
}

/// A passage feedback is pending on, as its copy froze it: the scene, the path to its block, and the words it quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPassage {
    pub scene: SceneId,
    pub block_path: Vec<u32>,
    pub quote: String,
}

impl PendingPassage {
    /// The passage a piece of feedback is about; none for one about a scene, a section or the whole.
    pub fn of(piece: &Feedback) -> Option<Self> {
        let About::ReadingCopy { place, .. } = &piece.about;
        match place {
            ReadingCopyPlace::Passage {
                scene,
                block_path,
                quote,
                ..
            } => Some(Self {
                scene: scene.clone(),
                block_path: block_path.clone(),
                quote: quote.clone(),
            }),
            _ => None,
        }
    }
}

/// How much feedback one subject holds, as you count it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeedbackCount {
    /// The feedback submitted and not done yet.
    pub not_done: u32,
    /// Your own drafts on it.
    pub your_drafts: u32,
}

/// A piece of feedback, as whoever may see it finds it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Feedback {
    pub id: FeedbackId,
    pub about: About,
    pub kind: FeedbackKind,
    pub comment: Vec<CommentBlock>,
    pub draft: bool,
    pub by_you: bool,
    /// Who wrote it, by name, where that is known.
    pub written_by: Option<String>,
    /// Whether whoever wrote it is a guest.
    pub by_a_guest: bool,
    pub written_at: OffsetDateTime,
    pub submitted_at: Option<OffsetDateTime>,
    /// Whether what it says was changed after it was submitted.
    pub edited: bool,
    /// Whether the authors marked it done.
    pub done: bool,
    /// How many replies it has.
    pub replies: u32,
    /// Whether its words were erased as its writer left; it keeps its place, saying nothing.
    pub erased: bool,
}

/// A reply on a piece of feedback given, its root, sent at once; threads on a reading copy are flat.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reply {
    pub id: FeedbackId,
    pub root: FeedbackId,
    pub comment: Vec<CommentBlock>,
    pub by_you: bool,
    /// Who wrote it, by name, where that is known.
    pub written_by: Option<String>,
    /// Whether whoever wrote it is a guest.
    pub by_a_guest: bool,
    pub written_at: OffsetDateTime,
    /// Whether what it says was changed after it was sent.
    pub edited: bool,
    /// Whether its words were erased as its writer left; it keeps its place, saying nothing.
    pub erased: bool,
}

/// A reply, as the feedback tells it.
/// A reply is about the piece it replies to; anything else is no reply.
pub fn to_reply(dto: FeedbackDTO) -> Result<Reply, ApiError> {
    let AboutDTO::Feedback { feedback: root } = dto.about else {
        return Err(ApiError::Unexpected);
    };

    Ok(Reply {
        id: FeedbackId::from(dto.id),
        root: FeedbackId::from(root),
        comment: dto
            .comment
            .into_iter()
            .map(crate::feedback::model::to_comment_block)
            .collect(),
        by_you: dto.by_you,
        written_by: dto.written_by,
        by_a_guest: dto.by_a_guest,
        written_at: crate::feedback::model::moment(&dto.written_at)?,
        edited: dto.edited,
        erased: dto.erased,
    })
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

/// A piece of feedback, as the feedback tells it.
pub fn to_feedback(dto: FeedbackDTO) -> Result<Feedback, ApiError> {
    Ok(Feedback {
        id: FeedbackId::from(dto.id),
        about: crate::feedback::model::to_about(dto.about)?,
        kind: crate::feedback::model::to_feedback_kind(dto.kind),
        comment: dto
            .comment
            .into_iter()
            .map(crate::feedback::model::to_comment_block)
            .collect(),
        draft: dto.draft,
        by_you: dto.by_you,
        written_by: dto.written_by,
        by_a_guest: dto.by_a_guest,
        written_at: crate::feedback::model::moment(&dto.written_at)?,
        submitted_at: dto
            .submitted_at
            .as_deref()
            .map(crate::feedback::model::moment)
            .transpose()?,
        edited: dto.edited,
        done: dto.done,
        replies: dto.replies,
        erased: dto.erased,
    })
}

/// What a piece of feedback is about, as the feedback tells it.
/// A comment is about a place in a reading copy; a reply, about another piece, is read as a reply instead.
pub fn to_about(dto: AboutDTO) -> Result<About, ApiError> {
    match dto {
        AboutDTO::ReadingCopy {
            reading_copy,
            place,
        } => Ok(About::ReadingCopy {
            reading_copy: ReadingCopyId::from(reading_copy),
            place: crate::feedback::model::to_reading_copy_place(place),
        }),
        AboutDTO::Feedback { .. } => Err(ApiError::Unexpected),
    }
}

/// Where in a reading copy a piece of feedback is, as the feedback tells it.
pub fn to_reading_copy_place(dto: ReadingCopyPlaceDTO) -> ReadingCopyPlace {
    match dto {
        ReadingCopyPlaceDTO::Passage {
            scene,
            block_path,
            from,
            to,
            quote,
        } => ReadingCopyPlace::Passage {
            scene: SceneId::from(scene),
            block_path,
            from,
            to,
            quote,
        },
        ReadingCopyPlaceDTO::Scene { scene } => ReadingCopyPlace::Scene(SceneId::from(scene)),
        ReadingCopyPlaceDTO::Section { section } => {
            ReadingCopyPlace::Section(SectionId::from(section))
        }
        ReadingCopyPlaceDTO::Whole => ReadingCopyPlace::Whole,
    }
}

impl From<&About> for AboutDTO {
    fn from(about: &About) -> Self {
        match about {
            About::ReadingCopy {
                reading_copy,
                place,
            } => Self::ReadingCopy {
                reading_copy: reading_copy.to_string(),
                place: match place {
                    ReadingCopyPlace::Passage {
                        scene,
                        block_path,
                        from,
                        to,
                        quote,
                    } => ReadingCopyPlaceDTO::Passage {
                        scene: scene.to_string(),
                        block_path: block_path.clone(),
                        from: *from,
                        to: *to,
                        quote: quote.clone(),
                    },
                    ReadingCopyPlace::Scene(scene) => ReadingCopyPlaceDTO::Scene {
                        scene: scene.to_string(),
                    },
                    ReadingCopyPlace::Section(section) => ReadingCopyPlaceDTO::Section {
                        section: section.to_string(),
                    },
                    ReadingCopyPlace::Whole => ReadingCopyPlaceDTO::Whole,
                },
            },
        }
    }
}
