use std::collections::{HashMap, HashSet};

use eventsourcing::{AccountId, Agent, GuestId};

use crate::about::Subject;
use crate::catalog::CataloguedFeedback;
use crate::comment::Mentioned;
use crate::error::FeedbackError;
use crate::feedback;
use crate::feedback::remembered::AnsweredOnce;
use crate::feedback::{FeedbackCore, ListedFeedback};
use crate::id::FeedbackId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::Feedback;

impl CataloguedFeedback {
    /// The piece as the catalog keeps it, while it still holds its place; a deleted one is kept no more,
    /// and an erased one is kept without its words.
    pub(crate) fn of(id: FeedbackId, piece: &Feedback) -> Option<Self> {
        Some(Self {
            id,
            project: piece.project().clone(),
            about: piece.about()?.clone(),
            visibility: piece.visibility(),
            comment: piece.comment().cloned(),
            written_by: piece.written_by().clone(),
            written_at: piece.written_at(),
            submitted_at: piece.submitted_at(),
            edited: piece.is_edited(),
            done: piece.is_done(),
        })
    }
}

/// Someone feedback may mention, and the name they go by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mentionable {
    pub who: Agent,
    pub name: String,
}

/// Whoever gave feedback, and their name where it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Giver {
    pub agent: Agent,
    pub name: Option<String>,
}

/// The names agents go by, where they are known: an account's it signed up with, a guest's they go by.
#[derive(Debug, Default)]
pub(crate) struct Names {
    accounts: HashMap<AccountId, String>,
    guests: HashMap<GuestId, String>,
}

impl Names {
    pub(crate) fn of(&self, agent: &Agent) -> Option<String> {
        match agent {
            Agent::Account(account) => self.accounts.get(account).cloned(),
            Agent::Guest(guest) => self.guests.get(guest).cloned(),
            Agent::Local | Agent::System => None,
        }
    }
}

impl FeedbackCore {
    /// The name an agent signed up with, where it is known.
    pub async fn name_of(&self, agent: &Agent) -> Result<Option<String>, FeedbackError> {
        let names = self.names_of(std::iter::once(agent)).await?;

        Ok(names.of(agent))
    }

    /// The names of the accounts and the guests among these agents, where they are known.
    pub(crate) async fn names_of<'a>(
        &self,
        agents: impl Iterator<Item = &'a Agent>,
    ) -> Result<Names, FeedbackError> {
        let mut accounts: Vec<AccountId> = Vec::new();
        let mut guests: Vec<GuestId> = Vec::new();
        for agent in agents {
            match agent {
                Agent::Account(account) => accounts.push(account.clone()),
                Agent::Guest(guest) => guests.push(guest.clone()),
                Agent::Local | Agent::System => {}
            }
        }
        accounts.sort_by_key(ToString::to_string);
        accounts.dedup();
        guests.sort_by_key(ToString::to_string);
        guests.dedup();

        Ok(Names {
            accounts: self.accounts.names.names_of(&accounts).await?,
            guests: match guests.is_empty() {
                true => HashMap::new(),
                false => self.guests.names_of(&guests).await?,
            },
        })
    }

    /// The pieces as listed, each with its writer's name where it is known, and the comments given with how many replies they have.
    pub(crate) async fn listed(
        &self,
        pieces: Vec<CataloguedFeedback>,
    ) -> Result<Vec<ListedFeedback>, FeedbackError> {
        let mentioned: Vec<Agent> = pieces
            .iter()
            .flat_map(CataloguedFeedback::mentioned)
            .map(|who| Agent::from(&who))
            .collect();
        let names = self
            .names_of(
                pieces
                    .iter()
                    .map(|piece| &piece.written_by)
                    .chain(mentioned.iter()),
            )
            .await?;
        let given_on: Vec<Subject> = pieces
            .iter()
            .filter(|piece| !piece.is_draft() && piece.about.replying_to().is_none())
            .map(|piece| Subject::Feedback(piece.id))
            .collect();
        let replies: HashMap<FeedbackId, usize> = match given_on.is_empty() {
            true => HashMap::new(),
            false => self
                .feedback
                .counted_on(&given_on, &Agent::System)
                .await?
                .into_iter()
                .filter_map(|counted| match counted.subject {
                    Subject::Feedback(piece) => Some((piece, counted.submitted)),
                    Subject::ReadingCopy(_) => None,
                })
                .collect(),
        };

        let in_projects = self.mentioned_in_their_projects(&pieces).await?;
        let by_guests = self.written_by_guests(&pieces).await?;

        Ok(pieces
            .into_iter()
            .map(|piece| ListedFeedback::of(piece, &names, &replies, &in_projects, &by_guests))
            .collect())
    }

    /// The pieces a guest wrote: anyone without an account,
    /// and an account outside the project that was let in to the copy the piece is given in.
    /// Whoever may read a project, and who was let in to a copy, is asked once for every writer.
    pub(crate) async fn written_by_guests(
        &self,
        pieces: &[CataloguedFeedback],
    ) -> Result<HashSet<FeedbackId>, FeedbackError> {
        let mut remembered = AnsweredOnce::default();
        let roots = self.roots_of(pieces).await?;
        let mut by_guests = HashSet::new();
        for piece in pieces {
            let a_guest = match &piece.written_by {
                Agent::Guest(_) => true,
                Agent::Account(_) => {
                    self.comes_as_a_guest_as_remembered(
                        &mut remembered,
                        &piece.written_by,
                        &piece.project,
                    )
                    .await?
                        && match crate::feedback::listing::copy_given_in(piece, &roots) {
                            Some(copy) => {
                                self.let_in_as_remembered(&mut remembered, &piece.written_by, &copy)
                                    .await?
                            }
                            None => false,
                        }
                }
                Agent::Local | Agent::System => false,
            };
            if a_guest {
                by_guests.insert(piece.id);
            }
        }

        Ok(by_guests)
    }

    /// The pieces the replies among these reply to, read together, by their ids; one gone is left out.
    pub(crate) async fn roots_of(
        &self,
        pieces: &[CataloguedFeedback],
    ) -> Result<HashMap<FeedbackId, CataloguedFeedback>, FeedbackError> {
        let mut roots: Vec<FeedbackId> = pieces
            .iter()
            .filter_map(|piece| piece.about.replying_to().copied())
            .collect();
        if roots.is_empty() {
            return Ok(HashMap::new());
        }
        roots.sort();
        roots.dedup();

        Ok(self
            .feedback
            .pieces(&roots)
            .await?
            .into_iter()
            .map(|root| (root.id, root))
            .collect())
    }

    /// Whom the pieces mention who are still in the project each is given in, by project and account,
    /// each asked of once.
    pub(crate) async fn mentioned_in_their_projects(
        &self,
        pieces: &[CataloguedFeedback],
    ) -> Result<HashSet<(ProjectLink, AccountId)>, FeedbackError> {
        let mut asked: HashSet<(ProjectLink, AccountId)> = HashSet::new();
        let mut in_projects = HashSet::new();
        for piece in pieces {
            for who in piece.mentioned() {
                let Mentioned::Account(account) = who else {
                    continue;
                };
                let pair = (piece.project.clone(), account.clone());
                if !asked.insert(pair.clone()) {
                    continue;
                }
                if self
                    .may_read(None, &Agent::Account(account), &piece.project)
                    .await?
                {
                    in_projects.insert(pair);
                }
            }
        }

        Ok(in_projects)
    }

    pub(crate) async fn listed_one(
        &self,
        piece: CataloguedFeedback,
    ) -> Result<ListedFeedback, FeedbackError> {
        let mut listed = self.listed(vec![piece]).await?;

        Ok(listed.remove(0))
    }
}

/// The reading copy a piece is given in: its own, or, for a reply, that of the piece it answers, among the roots read.
fn copy_given_in(
    piece: &CataloguedFeedback,
    roots: &HashMap<FeedbackId, CataloguedFeedback>,
) -> Option<ReadingCopyLink> {
    match piece.about.replying_to() {
        Some(root) => roots
            .get(root)
            .and_then(|root| feedback::reading_copy_of(&root.about)),
        None => feedback::reading_copy_of(&piece.about),
    }
}
