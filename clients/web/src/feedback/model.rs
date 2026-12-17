use std::collections::HashMap;
use std::fmt::{self, Display, Formatter};

use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, FeedbackDTO, FeedbackKindDTO, ListedGiverDTO,
    MentionedDTO, PendingDTO, ReadingCopyPlaceDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::http::ApiError;
use crate::outline::model::SectionId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FeedbackId(String);

impl From<String> for FeedbackId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl Display for FeedbackId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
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

impl From<FeedbackKindDTO> for FeedbackKind {
    fn from(dto: FeedbackKindDTO) -> Self {
        match dto {
            FeedbackKindDTO::Comment => Self::Comment,
            FeedbackKindDTO::Remark => Self::Remark,
        }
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

/// What someone says in a piece of feedback.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommentBlock {
    Paragraph(Vec<CommentRun>),
    List {
        ordered: bool,
        items: Vec<Vec<CommentRun>>,
    },
    /// A line quoted, as a reply quotes what it answers.
    Quote(Vec<CommentRun>),
}

/// Who is mentioned: an account, by its id, or a guest without one, by theirs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Account(String),
    Guest(String),
}

impl Who {
    /// The kind of mention and the id, as the comment editor takes them.
    pub fn kind_and_id(&self) -> (&'static str, &str) {
        match self {
            Self::Account(account) => ("account", account),
            Self::Guest(guest) => ("guest", guest),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommentRun {
    /// Someone mentioned, by their account, with the name they go by, none once their account is deleted,
    /// and whether they are still in the project, so their page may be opened.
    Mention {
        who: Who,
        name: Option<String>,
        in_project: bool,
    },
    Text {
        text: String,
        emphasis: bool,
        strong: bool,
        link: Option<String>,
    },
    Break,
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

impl From<ListedGiverDTO> for Giver {
    fn from(dto: ListedGiverDTO) -> Self {
        Self {
            a_guest: dto.giver.starts_with("guest:"),
            giver: dto.giver,
            by_you: dto.by_you,
            name: dto.name,
        }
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

impl From<PendingDTO> for Pending {
    fn from(dto: PendingDTO) -> Self {
        Self {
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

impl TryFrom<FeedbackDTO> for Reply {
    type Error = ApiError;

    /// A reply is about the piece it replies to; anything else is no reply.
    fn try_from(dto: FeedbackDTO) -> Result<Self, ApiError> {
        let AboutDTO::Feedback { feedback: root } = dto.about else {
            return Err(ApiError::Unexpected);
        };

        Ok(Self {
            id: FeedbackId::from(dto.id),
            root: FeedbackId::from(root),
            comment: dto.comment.into_iter().map(CommentBlock::from).collect(),
            by_you: dto.by_you,
            written_by: dto.written_by,
            by_a_guest: dto.by_a_guest,
            written_at: moment(&dto.written_at)?,
            edited: dto.edited,
            erased: dto.erased,
        })
    }
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

impl TryFrom<FeedbackDTO> for Feedback {
    type Error = ApiError;

    fn try_from(dto: FeedbackDTO) -> Result<Self, ApiError> {
        Ok(Self {
            id: FeedbackId::from(dto.id),
            about: About::try_from(dto.about)?,
            kind: FeedbackKind::from(dto.kind),
            comment: dto.comment.into_iter().map(CommentBlock::from).collect(),
            draft: dto.draft,
            by_you: dto.by_you,
            written_by: dto.written_by,
            by_a_guest: dto.by_a_guest,
            written_at: moment(&dto.written_at)?,
            submitted_at: dto.submitted_at.as_deref().map(moment).transpose()?,
            edited: dto.edited,
            done: dto.done,
            replies: dto.replies,
            erased: dto.erased,
        })
    }
}

impl TryFrom<AboutDTO> for About {
    type Error = ApiError;

    /// A comment is about a place in a reading copy; a reply, about another piece, is read as a reply instead.
    fn try_from(dto: AboutDTO) -> Result<Self, ApiError> {
        match dto {
            AboutDTO::ReadingCopy {
                reading_copy,
                place,
            } => Ok(Self::ReadingCopy {
                reading_copy: ReadingCopyId::from(reading_copy),
                place: ReadingCopyPlace::from(place),
            }),
            AboutDTO::Feedback { .. } => Err(ApiError::Unexpected),
        }
    }
}

impl From<ReadingCopyPlaceDTO> for ReadingCopyPlace {
    fn from(dto: ReadingCopyPlaceDTO) -> Self {
        match dto {
            ReadingCopyPlaceDTO::Passage {
                scene,
                block_path,
                from,
                to,
                quote,
            } => Self::Passage {
                scene: SceneId::from(scene),
                block_path,
                from,
                to,
                quote,
            },
            ReadingCopyPlaceDTO::Scene { scene } => Self::Scene(SceneId::from(scene)),
            ReadingCopyPlaceDTO::Section { section } => Self::Section(SectionId::from(section)),
            ReadingCopyPlaceDTO::Whole => Self::Whole,
        }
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

impl From<CommentBlockDTO> for CommentBlock {
    fn from(dto: CommentBlockDTO) -> Self {
        match dto {
            CommentBlockDTO::Paragraph { runs } => {
                Self::Paragraph(runs.into_iter().map(CommentRun::from).collect())
            }
            CommentBlockDTO::List { ordered, items } => Self::List {
                ordered,
                items: items
                    .into_iter()
                    .map(|item| item.into_iter().map(CommentRun::from).collect())
                    .collect(),
            },
            CommentBlockDTO::Quote { runs } => {
                Self::Quote(runs.into_iter().map(CommentRun::from).collect())
            }
        }
    }
}

impl From<CommentRunDTO> for CommentRun {
    fn from(dto: CommentRunDTO) -> Self {
        match dto {
            CommentRunDTO::Mention {
                who,
                name,
                in_project,
            } => Self::Mention {
                who: match who {
                    MentionedDTO::Account { account } => Who::Account(account),
                    MentionedDTO::Guest { guest } => Who::Guest(guest),
                },
                name,
                in_project,
            },
            CommentRunDTO::Text {
                text,
                emphasis,
                strong,
                link,
            } => Self::Text {
                text,
                emphasis,
                strong,
                link,
            },
            CommentRunDTO::Break => Self::Break,
        }
    }
}

impl From<&CommentBlock> for CommentBlockDTO {
    fn from(block: &CommentBlock) -> Self {
        match block {
            CommentBlock::Paragraph(runs) => Self::Paragraph {
                runs: runs.iter().map(CommentRunDTO::from).collect(),
            },
            CommentBlock::List { ordered, items } => Self::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| item.iter().map(CommentRunDTO::from).collect())
                    .collect(),
            },
            CommentBlock::Quote(runs) => Self::Quote {
                runs: runs.iter().map(CommentRunDTO::from).collect(),
            },
        }
    }
}

impl From<&CommentRun> for CommentRunDTO {
    fn from(run: &CommentRun) -> Self {
        match run {
            CommentRun::Mention {
                who,
                name,
                in_project,
            } => Self::Mention {
                who: match who {
                    Who::Account(account) => MentionedDTO::Account {
                        account: account.clone(),
                    },
                    Who::Guest(guest) => MentionedDTO::Guest {
                        guest: guest.clone(),
                    },
                },
                name: name.clone(),
                in_project: *in_project,
            },
            CommentRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => Self::Text {
                text: text.clone(),
                emphasis: *emphasis,
                strong: *strong,
                link: link.clone(),
            },
            CommentRun::Break => Self::Break,
        }
    }
}
