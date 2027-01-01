use std::sync::Arc;

use comments_contract::{GivenCommentChangeDTO, SubjectDTO};
use comments_core::{CommentId, CommentsFollowers, Hearers, ProjectLink, Subject};
use live::Teller;
use transactions::Transaction;

use crate::GivenCommentChanges;

/// Tells whoever follows a project's comments live of each piece given there that changed, once it is committed.
pub struct TellingFollowers {
    teller: Arc<Teller<GivenCommentChanges>>,
}

impl TellingFollowers {
    pub fn new(teller: Teller<GivenCommentChanges>) -> Self {
        Self {
            teller: Arc::new(teller),
        }
    }

    fn told(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        hearers: &Hearers,
        change: GivenCommentChangeDTO,
    ) {
        let channel = match hearers {
            Hearers::TheProject => GivenCommentChanges::in_project(project.clone()),
            Hearers::ItsWriterAlone(writer) => {
                GivenCommentChanges::heard_by(project.clone(), writer)
            }
        };
        let (teller, piece) = (self.teller.clone(), piece.to_string());

        transaction.after_commit(async move {
            teller.tell(channel, &piece, change);
        });
    }
}

impl CommentsFollowers for TellingFollowers {
    fn given_changed(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        subject: &Subject,
        hearers: &Hearers,
    ) {
        self.told(
            transaction,
            project,
            piece,
            hearers,
            GivenCommentChangeDTO::Changed {
                subject: to_subject_name(subject),
            },
        );
    }

    fn given_gone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        piece: &CommentId,
        subject: &Subject,
        hearers: &Hearers,
    ) {
        self.told(
            transaction,
            project,
            piece,
            hearers,
            GivenCommentChangeDTO::Gone {
                subject: to_subject_name(subject),
            },
        );
    }
}

/// A subject as `subjects=` names it.
pub(crate) fn to_subject_name(subject: &Subject) -> String {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
        Subject::Comment(piece) => SubjectDTO::Comment(piece.to_string()),
        Subject::LiveWork(project) => SubjectDTO::LiveWork(project.to_string()),
    }
    .to_string()
}
