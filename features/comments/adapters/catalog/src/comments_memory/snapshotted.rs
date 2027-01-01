use std::collections::HashMap;

use comments_core::{CataloguedComment, ProjectLink, WithTheirComments};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::InMemoryCommentCatalog;
use crate::kept::comments::{self, KeptAbout, KeptBlock};
use crate::written::{self, WrittenAgent, WrittenVisibility};

#[derive(Serialize, Deserialize)]
struct Written {
    pieces: Vec<WrittenPiece>,
    gone_writers: Vec<WrittenGoneWriter>,
}

#[derive(Serialize, Deserialize)]
struct WrittenPiece {
    id: String,
    project: String,
    about: KeptAbout,
    visibility: WrittenVisibility,
    text: Option<Vec<KeptBlock>>,
    written_by: WrittenAgent,
    #[serde(with = "time::serde::rfc3339")]
    written_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    submitted_at: Option<OffsetDateTime>,
    edited: bool,
    done: bool,
    #[serde(default)]
    in_the_trash: bool,
}

#[derive(Serialize, Deserialize)]
struct WrittenGoneWriter {
    writer: WrittenAgent,
    with_their_comments: WrittenWithTheirComments,
    #[serde(with = "time::serde::rfc3339")]
    gone_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WrittenWithTheirComments {
    Erase,
    Keep,
}

/// Every comment with what it is about, what it says, who wrote it and how far it was worked through,
/// and the tombstone of each writer who is gone with what they asked of their comments.
impl Snapshotted for InMemoryCommentCatalog {
    fn held(&self) -> Value {
        let mut pieces: Vec<WrittenPiece> = self.read().iter().map(written_piece).collect();
        pieces.sort_by(|one, other| one.id.cmp(&other.id));
        let mut gone_writers: Vec<WrittenGoneWriter> = self
            .gone_writers
            .read()
            .expect("comments catalog lock poisoned")
            .iter()
            .map(
                |(writer, (with_their_comments, gone_at))| WrittenGoneWriter {
                    writer: written::written_agent(writer),
                    with_their_comments: match with_their_comments {
                        WithTheirComments::Erase => WrittenWithTheirComments::Erase,
                        WithTheirComments::Keep => WrittenWithTheirComments::Keep,
                    },
                    gone_at: *gone_at,
                },
            )
            .collect();
        gone_writers.sort_by(|one, other| one.writer.cmp(&other.writer));

        snapshots::written(&Written {
            pieces,
            gone_writers,
        })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let pieces = written
            .pieces
            .into_iter()
            .map(read_piece)
            .collect::<Result<Vec<_>, _>>()?;
        let gone_writers: HashMap<_, _> = written
            .gone_writers
            .into_iter()
            .map(|each| {
                (
                    written::read_agent(each.writer),
                    (
                        match each.with_their_comments {
                            WrittenWithTheirComments::Erase => WithTheirComments::Erase,
                            WrittenWithTheirComments::Keep => WithTheirComments::Keep,
                        },
                        each.gone_at,
                    ),
                )
            })
            .collect();
        let mut kept_pieces = self.write();
        let mut kept_gone_writers = self.gone_writers();
        *kept_pieces = pieces;
        *kept_gone_writers = gone_writers;

        Ok(())
    }
}

fn written_piece(piece: &CataloguedComment) -> WrittenPiece {
    WrittenPiece {
        id: piece.id.to_string(),
        project: piece.project.to_string(),
        about: comments::kept_about(&piece.about),
        visibility: written::written_visibility(piece.visibility),
        text: piece.text.as_ref().map(comments::kept_comment),
        written_by: written::written_agent(&piece.written_by),
        written_at: piece.written_at,
        submitted_at: piece.submitted_at,
        edited: piece.edited,
        done: piece.done,
        in_the_trash: piece.in_the_trash,
    }
}

fn read_piece(written: WrittenPiece) -> Result<CataloguedComment, Unreadable> {
    Ok(CataloguedComment {
        id: written::read_comment_id(&written.id)?,
        project: ProjectLink::from(written.project),
        about: comments::about_of(written.about).map_err(written::unreadable)?,
        visibility: written::read_visibility(written.visibility),
        text: written
            .text
            .map(comments::comment_of)
            .transpose()
            .map_err(written::unreadable)?,
        written_by: written::read_agent(written.written_by),
        written_at: written.written_at,
        submitted_at: written.submitted_at,
        edited: written.edited,
        done: written.done,
        in_the_trash: written.in_the_trash,
    })
}
