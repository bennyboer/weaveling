//! What a piece is about, what it says and who sees it, as the comments table keeps them, in their own form.

use std::str::FromStr;

#[cfg(any(feature = "postgres", feature = "sqlite"))]
use comments_core::Visibility;
use comments_core::{
    About, BlockPath, CatalogError, CommentBlock, CommentId, CommentRun, CommentText,
    LiveWorkPlace, Mentioned, ProjectLink, ReadingCopyLink, ReadingCopyPlace, SceneLink,
    SectionLink,
};
use eventsourcing::{AccountId, GuestId};
use serde::{Deserialize, Serialize};

use crate::kept::NoLongerReadable;

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptAbout {
    ReadingCopy {
        reading_copy: String,
        place: KeptPlace,
    },
    Comment {
        comment: String,
    },
    LiveWork {
        project: String,
        place: KeptLiveWorkPlace,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptLiveWorkPlace {
    Passage { scene: String, quote: String },
    Scene(String),
    Section(String),
}

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptPlace {
    Passage {
        scene: String,
        block_path: Vec<u32>,
        from: u32,
        to: u32,
        quote: String,
    },
    Scene(String),
    Section(String),
    Whole,
}

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptBlock {
    Paragraph(Vec<KeptRun>),
    List {
        ordered: bool,
        items: Vec<Vec<KeptRun>>,
    },
    Quote(Vec<KeptRun>),
}

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptRun {
    Text {
        text: String,
        emphasis: bool,
        strong: bool,
        link: Option<String>,
    },
    Break,
    Mention {
        who: KeptMentioned,
    },
}

#[derive(Serialize, Deserialize)]
pub(crate) enum KeptMentioned {
    Account(String),
    Guest(String),
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// What a piece is about, as its row keeps it.
pub(crate) fn to_about_column(about: &About) -> String {
    serde_json::to_string(&kept_about(about)).expect("what a piece is about is plain data")
}

/// What a piece is about, in the catalog's own form.
pub(crate) fn kept_about(about: &About) -> KeptAbout {
    match about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => KeptAbout::ReadingCopy {
            reading_copy: reading_copy.to_string(),
            place: match place {
                ReadingCopyPlace::Passage {
                    scene,
                    block_path,
                    from,
                    to,
                    quote,
                } => KeptPlace::Passage {
                    scene: scene.to_string(),
                    block_path: block_path.indices().to_vec(),
                    from: *from,
                    to: *to,
                    quote: quote.clone(),
                },
                ReadingCopyPlace::Scene(scene) => KeptPlace::Scene(scene.to_string()),
                ReadingCopyPlace::Section(section) => KeptPlace::Section(section.to_string()),
                ReadingCopyPlace::Whole => KeptPlace::Whole,
            },
        },
        About::Comment { comment: comments } => KeptAbout::Comment {
            comment: comments.to_string(),
        },
        About::LiveWork { project, place } => KeptAbout::LiveWork {
            project: project.to_string(),
            place: match place {
                LiveWorkPlace::Passage { scene, quote } => KeptLiveWorkPlace::Passage {
                    scene: scene.to_string(),
                    quote: quote.clone(),
                },
                LiveWorkPlace::Scene(scene) => KeptLiveWorkPlace::Scene(scene.to_string()),
                LiveWorkPlace::Section(section) => KeptLiveWorkPlace::Section(section.to_string()),
            },
        },
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// What a piece is about, read back from its row.
pub(crate) fn to_about(json: &str) -> Result<About, CatalogError> {
    let kept: KeptAbout = serde_json::from_str(json).map_err(CatalogError::backend)?;

    about_of(kept)
}

/// What a piece is about, read back from the catalog's own form.
pub(crate) fn about_of(kept: KeptAbout) -> Result<About, CatalogError> {
    Ok(match kept {
        KeptAbout::ReadingCopy {
            reading_copy,
            place,
        } => About::ReadingCopy {
            reading_copy: ReadingCopyLink::from(reading_copy),
            place: match place {
                KeptPlace::Passage {
                    scene,
                    block_path,
                    from,
                    to,
                    quote,
                } => ReadingCopyPlace::Passage {
                    scene: SceneLink::from(scene),
                    block_path: BlockPath::new(block_path),
                    from,
                    to,
                    quote,
                },
                KeptPlace::Scene(scene) => ReadingCopyPlace::Scene(SceneLink::from(scene)),
                KeptPlace::Section(section) => {
                    ReadingCopyPlace::Section(SectionLink::from(section))
                }
                KeptPlace::Whole => ReadingCopyPlace::Whole,
            },
        },
        KeptAbout::Comment { comment: comments } => About::Comment {
            comment: CommentId::from_str(&comments).map_err(|_| {
                CatalogError::backend(NoLongerReadable("the piece a reply answers"))
            })?,
        },
        KeptAbout::LiveWork { project, place } => About::LiveWork {
            project: ProjectLink::from(project),
            place: match place {
                KeptLiveWorkPlace::Passage { scene, quote } => LiveWorkPlace::Passage {
                    scene: SceneLink::from(scene),
                    quote,
                },
                KeptLiveWorkPlace::Scene(scene) => LiveWorkPlace::Scene(SceneLink::from(scene)),
                KeptLiveWorkPlace::Section(section) => {
                    LiveWorkPlace::Section(SectionLink::from(section))
                }
            },
        },
    })
}

fn to_kept_run(run: &CommentRun) -> KeptRun {
    match run {
        CommentRun::Text {
            text,
            emphasis,
            strong,
            link,
        } => KeptRun::Text {
            text: text.clone(),
            emphasis: *emphasis,
            strong: *strong,
            link: link.clone(),
        },
        CommentRun::Break => KeptRun::Break,
        CommentRun::Mention { who } => KeptRun::Mention {
            who: match who {
                Mentioned::Account(account) => KeptMentioned::Account(account.to_string()),
                Mentioned::Guest(guest) => KeptMentioned::Guest(guest.to_string()),
            },
        },
    }
}

fn to_run(kept: KeptRun) -> CommentRun {
    match kept {
        KeptRun::Text {
            text,
            emphasis,
            strong,
            link,
        } => CommentRun::Text {
            text,
            emphasis,
            strong,
            link,
        },
        KeptRun::Break => CommentRun::Break,
        KeptRun::Mention { who } => CommentRun::Mention {
            who: match who {
                KeptMentioned::Account(account) => {
                    Mentioned::Account(AccountId::from(account.as_str()))
                }
                KeptMentioned::Guest(guest) => Mentioned::Guest(GuestId::from(guest.as_str())),
            },
        },
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// What a piece says, as its row keeps it.
pub(crate) fn to_comment_column(text: &CommentText) -> String {
    serde_json::to_string(&kept_comment(text)).expect("what a piece says is plain data")
}

/// What a piece says, in the catalog's own form.
pub(crate) fn kept_comment(text: &CommentText) -> Vec<KeptBlock> {
    text.blocks()
        .iter()
        .map(|block| match block {
            CommentBlock::Paragraph(runs) => {
                KeptBlock::Paragraph(runs.iter().map(to_kept_run).collect())
            }
            CommentBlock::List { ordered, items } => KeptBlock::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| item.iter().map(to_kept_run).collect())
                    .collect(),
            },
            CommentBlock::Quote(runs) => KeptBlock::Quote(runs.iter().map(to_kept_run).collect()),
        })
        .collect()
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// What a piece says, read back from its row.
pub(crate) fn to_comment(json: &str) -> Result<CommentText, CatalogError> {
    let kept: Vec<KeptBlock> = serde_json::from_str(json).map_err(CatalogError::backend)?;

    comment_of(kept)
}

/// What a piece says, read back from the catalog's own form.
pub(crate) fn comment_of(kept: Vec<KeptBlock>) -> Result<CommentText, CatalogError> {
    let blocks = kept
        .into_iter()
        .map(|block| match block {
            KeptBlock::Paragraph(runs) => {
                CommentBlock::Paragraph(runs.into_iter().map(to_run).collect())
            }
            KeptBlock::List { ordered, items } => CommentBlock::List {
                ordered,
                items: items
                    .into_iter()
                    .map(|item| item.into_iter().map(to_run).collect())
                    .collect(),
            },
            KeptBlock::Quote(runs) => CommentBlock::Quote(runs.into_iter().map(to_run).collect()),
        })
        .collect();

    CommentText::new(blocks).map_err(|_| CatalogError::backend(NoLongerReadable("a comment")))
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// Where in its subject a piece lies, as two columns keep it to be asked by: in a reading copy's text the scene,
/// on it or a passage in it, or the section itself; none for a whole copy. The exact place is kept with what it is about.
pub(crate) fn to_place_columns(about: &About) -> (Option<String>, Option<String>) {
    match (about.in_scene(), about.on_section()) {
        (Some(scene), _) => (Some("scene".to_owned()), Some(scene.to_string())),
        (None, Some(section)) => (Some("section".to_owned()), Some(section.to_string())),
        (None, None) => (None, None),
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// Who sees a piece, as its row keeps it.
pub(crate) fn to_visibility_column(visibility: Visibility) -> &'static str {
    match visibility {
        Visibility::Members => MEMBERS,
        Visibility::Readers => "readers",
        Visibility::Private => "private",
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// Who sees a piece, read back from its row.
pub(crate) fn to_visibility(text: &str) -> Result<Visibility, CatalogError> {
    match text {
        MEMBERS => Ok(Visibility::Members),
        "readers" => Ok(Visibility::Readers),
        "private" => Ok(Visibility::Private),
        _ => Err(CatalogError::Backend(
            format!("a piece seen by nobody known: {text}").into(),
        )),
    }
}

#[cfg(any(feature = "postgres", feature = "sqlite"))]
/// How a row names a comment seen by the members, which is all that is ever pending.
pub(crate) const MEMBERS: &str = "members";

#[cfg(all(test, any(feature = "postgres", feature = "sqlite")))]
mod tests {
    use super::*;

    fn said(text: &str, strong: bool) -> CommentRun {
        CommentRun::Text {
            text: text.to_owned(),
            emphasis: false,
            strong,
            link: None,
        }
    }

    #[test]
    fn a_comment_is_read_back_as_it_was_kept_its_quotes_and_lists_with_it() {
        // given: a comment quoting a reply, then saying something and listing two things
        let comment = CommentText::new(vec![
            CommentBlock::Quote(vec![said("Bea", true), said(": Lovely.", false)]),
            CommentBlock::Paragraph(vec![
                CommentRun::Mention {
                    who: Mentioned::Account(AccountId::from("account_bea")),
                },
                said(" agrees.", false),
                CommentRun::Mention {
                    who: Mentioned::Guest(GuestId::from("guest_priya")),
                },
            ]),
            CommentBlock::Paragraph(vec![said("Thanks!", false), CommentRun::Break]),
            CommentBlock::List {
                ordered: true,
                items: vec![vec![said("one", false)], vec![said("two", true)]],
            },
        ])
        .expect("a comment saying something is fine");

        // when: it is kept and read back
        let read = to_comment(&to_comment_column(&comment));

        // then: it is the same comment
        assert_eq!(read.ok(), Some(comment));
    }

    #[test]
    fn a_reply_is_read_back_on_the_piece_it_replies_to() {
        // given: a reply, given on a piece
        let about = About::Comment {
            comment: CommentId::generate(time::OffsetDateTime::UNIX_EPOCH),
        };

        // when: it is kept and read back
        let read = to_about(&to_about_column(&about));

        // then: it is the same
        assert_eq!(read.ok(), Some(about));
    }
}
