/// What a comment says, in blocks and runs, and who is mentioned in it.
mod comment;

pub use comment::{
    CommentBlock, CommentRun, Who, to_comment_block, to_comment_block_dto, to_comment_run,
    to_comment_run_dto, to_who,
};

use std::collections::HashMap;

use comments_contract::{
    AboutDTO, CommentDTO, ListedGiverDTO, LiveWorkPlaceDTO, PendingDTO, ReadingCopyPlaceDTO,
    VisibilityDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::outline::model::SectionId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::networking::http::ApiError;

crate::shared::ids::id! {
    /// Names a comment.
    CommentId
}

/// What a comment is about: the thing it is given on, and where in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum About {
    ReadingCopy {
        reading_copy: ReadingCopyId,
        place: ReadingCopyPlace,
    },
    /// On the project's live work, which only its members see.
    LiveWork {
        project: ProjectId,
        place: LiveWorkPlace,
    },
}

impl About {
    /// The copy it was given in and the place in it; none for a comment on the live work.
    pub fn in_reading_copy(&self) -> Option<(&ReadingCopyId, &ReadingCopyPlace)> {
        match self {
            Self::ReadingCopy {
                reading_copy,
                place,
            } => Some((reading_copy, place)),
            Self::LiveWork { .. } => None,
        }
    }

    /// The scene it is on, or a passage in it is; none for a section, the whole, or a copy's section.
    pub fn scene(&self) -> Option<&SceneId> {
        match self {
            Self::ReadingCopy {
                place: ReadingCopyPlace::Scene(scene) | ReadingCopyPlace::Passage { scene, .. },
                ..
            }
            | Self::LiveWork {
                place: LiveWorkPlace::Scene(scene) | LiveWorkPlace::Passage { scene, .. },
                ..
            } => Some(scene),
            _ => None,
        }
    }

    /// The section it is on itself, in a copy or in the live work.
    pub fn section(&self) -> Option<&SectionId> {
        match self {
            Self::ReadingCopy {
                place: ReadingCopyPlace::Section(section),
                ..
            }
            | Self::LiveWork {
                place: LiveWorkPlace::Section(section),
                ..
            } => Some(section),
            _ => None,
        }
    }

    /// The words of the passage it is on, as they read when it was written; none for all of a scene or section.
    pub fn quote(&self) -> Option<&str> {
        match self {
            Self::ReadingCopy {
                place: ReadingCopyPlace::Passage { quote, .. },
                ..
            }
            | Self::LiveWork {
                place: LiveWorkPlace::Passage { quote, .. },
                ..
            } => Some(quote),
            _ => None,
        }
    }
}

/// Where in the live work a comment is: on a passage of a scene, which a mark in the scene's text holds,
/// on a scene, or on a section.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LiveWorkPlace {
    Passage { scene: SceneId, quote: String },
    Scene(SceneId),
    Section(SectionId),
}

/// Who sees a comment: the members of the project,
/// every reader of the copy, guests too, which only an owner or an author writes for,
/// or its writer alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Visibility {
    #[default]
    Members,
    Readers,
    Private,
}

/// What a comment is, as the comments tells it.
pub fn to_visibility_dto(visibility: Visibility) -> VisibilityDTO {
    match visibility {
        Visibility::Members => VisibilityDTO::Members,
        Visibility::Readers => VisibilityDTO::Readers,
        Visibility::Private => VisibilityDTO::Private,
    }
}

pub fn to_visibility(dto: VisibilityDTO) -> Visibility {
    match dto {
        VisibilityDTO::Members => Visibility::Members,
        VisibilityDTO::Readers => Visibility::Readers,
        VisibilityDTO::Private => Visibility::Private,
    }
}

/// Where in a reading copy a comment is.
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

/// Whoever gave comments in a project: how the comments name them when asked for theirs alone,
/// whether it is you, and their name where the comments knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Giver {
    pub giver: String,
    pub by_you: bool,
    pub name: Option<String>,
    /// Whether the giver is a guest, rather than an account.
    pub a_guest: bool,
}

/// Whoever gave comments, as the comments list them.
pub fn to_giver(dto: ListedGiverDTO) -> Giver {
    Giver {
        a_guest: dto.giver.starts_with("guest:"),
        giver: dto.giver,
        by_you: dto.by_you,
        name: dto.name,
    }
}

/// How many comments given are not done yet in a project: on each scene, on it or a passage in it, and on each section itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub scenes: HashMap<SceneId, u32>,
    pub sections: HashMap<SectionId, u32>,
    /// All of it, on a whole copy too.
    pub total: u32,
}

/// How many comments are not done yet, as the comments count it.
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

/// A passage comments are pending on, as its copy froze it: the scene, the path to its block, and the words it quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingPassage {
    pub scene: SceneId,
    pub block_path: Vec<u32>,
    pub quote: String,
}

impl PendingPassage {
    /// The passage a comment is about; none for one about a scene, a section or the whole.
    pub fn of(piece: &Comment) -> Option<Self> {
        let (_, place) = piece.about.in_reading_copy()?;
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

/// How many comments one subject holds, as you count it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CommentCount {
    /// The comments submitted and not done yet.
    pub not_done: u32,
    /// Your own drafts on it.
    pub your_drafts: u32,
}

/// A comment, as whoever may see it finds it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    pub id: CommentId,
    pub about: About,
    pub visibility: Visibility,
    pub text: Vec<CommentBlock>,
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
    /// Whether anyone but its writer replied to it, so who sees it stays as it is.
    pub replied_to_by_others: bool,
    /// Whether it lies in the trash, kept in its place only for its replies, saying nothing until it is restored.
    pub in_the_trash: bool,
}

/// A reply on a comment given, its root, sent at once; threads on a reading copy are flat.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reply {
    pub id: CommentId,
    pub root: CommentId,
    pub text: Vec<CommentBlock>,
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

/// A reply, as the comments tells it.
/// A reply is about the piece it replies to; anything else is no reply.
pub fn to_reply(dto: CommentDTO) -> Result<Reply, ApiError> {
    let AboutDTO::Comment { comment: root } = dto.about else {
        return Err(ApiError::Unexpected);
    };

    Ok(Reply {
        id: CommentId::from(dto.id),
        root: CommentId::from(root),
        text: dto
            .text
            .into_iter()
            .map(crate::comments::model::to_comment_block)
            .collect(),
        by_you: dto.by_you,
        written_by: dto.written_by,
        by_a_guest: dto.by_a_guest,
        written_at: crate::comments::model::moment(&dto.written_at)?,
        edited: dto.edited,
        erased: dto.erased,
    })
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

/// A comment, as the comments tells it.
pub fn to_comment(dto: CommentDTO) -> Result<Comment, ApiError> {
    Ok(Comment {
        id: CommentId::from(dto.id),
        about: crate::comments::model::to_about(dto.about)?,
        visibility: crate::comments::model::to_visibility(dto.visibility),
        text: dto
            .text
            .into_iter()
            .map(crate::comments::model::to_comment_block)
            .collect(),
        draft: dto.draft,
        by_you: dto.by_you,
        written_by: dto.written_by,
        by_a_guest: dto.by_a_guest,
        written_at: crate::comments::model::moment(&dto.written_at)?,
        submitted_at: dto
            .submitted_at
            .as_deref()
            .map(crate::comments::model::moment)
            .transpose()?,
        edited: dto.edited,
        done: dto.done,
        replies: dto.replies,
        erased: dto.erased || dto.in_the_trash,
        replied_to_by_others: dto.replied_to_by_others,
        in_the_trash: dto.in_the_trash,
    })
}

/// What a comment is about, as the comments tells it.
/// A comment is about a place in a reading copy or in the live work; a reply, about another piece, is read as a reply instead.
pub fn to_about(dto: AboutDTO) -> Result<About, ApiError> {
    match dto {
        AboutDTO::ReadingCopy {
            reading_copy,
            place,
        } => Ok(About::ReadingCopy {
            reading_copy: ReadingCopyId::from(reading_copy),
            place: crate::comments::model::to_reading_copy_place(place),
        }),
        AboutDTO::LiveWork { project, place } => Ok(About::LiveWork {
            project: ProjectId::from(project),
            place: match place {
                LiveWorkPlaceDTO::Passage { scene, quote } => LiveWorkPlace::Passage {
                    scene: SceneId::from(scene),
                    quote,
                },
                LiveWorkPlaceDTO::Scene { scene } => LiveWorkPlace::Scene(SceneId::from(scene)),
                LiveWorkPlaceDTO::Section { section } => {
                    LiveWorkPlace::Section(SectionId::from(section))
                }
            },
        }),
        AboutDTO::Comment { .. } => Err(ApiError::Unexpected),
    }
}

/// Where in a reading copy a comment is, as the comments tells it.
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

/// What comments are about, as it is sent.
pub fn to_about_dto(about: &About) -> AboutDTO {
    match about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => AboutDTO::ReadingCopy {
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
        About::LiveWork { project, place } => AboutDTO::LiveWork {
            project: project.to_string(),
            place: match place {
                LiveWorkPlace::Passage { scene, quote } => LiveWorkPlaceDTO::Passage {
                    scene: scene.to_string(),
                    quote: quote.clone(),
                },
                LiveWorkPlace::Scene(scene) => LiveWorkPlaceDTO::Scene {
                    scene: scene.to_string(),
                },
                LiveWorkPlace::Section(section) => LiveWorkPlaceDTO::Section {
                    section: section.to_string(),
                },
            },
        },
    }
}
