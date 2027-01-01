use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use eventsourcing::{Agent, GuestId};

use crate::about::Subject;
use crate::catalog::CataloguedComment;
use crate::comment::Mentioned;
use crate::comments::limit;
use crate::comments::remembered::AnsweredOnce;
use crate::comments::{
    Asked, CommentsCore, Counted, Giver, ListedComment, Mentionable, Page, Pending, ReadAs, Status,
};
use crate::error::CommentsError;
use crate::id::CommentId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::piece::{MentionedAsGuests, SharedSubject, Visibility};

impl CommentsCore {
    /// A piece as the agent may find it: a draft or a comment for its writer alone only by whoever wrote it,
    /// comments submitted by anyone. Someone else's draft or comment for themselves alone is not there for them at all.
    /// To anyone who may not read its project, it is not there either.
    /// It is read from its own events, not from the catalog, so a piece just written is found at once.
    pub(crate) async fn found(
        &self,
        piece: &str,
        agent: &Agent,
    ) -> Result<CataloguedComment, CommentsError> {
        let id = CommentId::from_str(piece).map_err(|_| CommentsError::CommentNotThere)?;
        let standing = self
            .service
            .latest_if_any(None, &id)
            .await?
            .ok_or(CommentsError::CommentNotThere)?;
        let found = CataloguedComment::of(id, &standing.state)
            .filter(|_| !standing.state.is_deleted())
            .ok_or(CommentsError::CommentNotThere)?;
        if !found.is_found_by(agent) {
            return Err(CommentsError::CommentNotThere);
        }
        self.assert_may_see(&found, agent).await?;

        Ok(found)
    }

    /// The agent's own drafts where asked, oldest first, which only they see until they submit them.
    /// At most `COUNTED_AT_ONCE` subjects and places are looked on at once.
    pub async fn drafts(
        &self,
        asked: &Asked,
        agent: &Agent,
    ) -> Result<Vec<ListedComment>, CommentsError> {
        asked.assert_within_limit()?;
        self.readable(asked, agent).await?;
        let asked = &self.within_taken_in(asked).await?;

        self.listed(self.comments.drafts_of(asked, agent).await?)
            .await
    }

    /// How many comments each subject holds, in the order asked, at most `COUNTED_AT_ONCE` of them.
    /// To a guest, the thread of a comment for the readers counts only the replies they see in it.
    pub async fn counted_on(
        &self,
        subjects: Vec<Subject>,
        agent: &Agent,
    ) -> Result<Vec<Counted>, CommentsError> {
        limit::assert_within(subjects.len())?;
        self.assert_may_count_on(&subjects, agent).await?;
        let mut counted = self.comments.counted_on(&subjects, agent).await?;
        let threads: Vec<CommentId> = subjects
            .iter()
            .filter_map(|subject| match subject {
                Subject::Comment(root) => Some(*root),
                Subject::ReadingCopy(_) | Subject::LiveWork(_) => None,
            })
            .collect();
        if threads.is_empty() {
            return Ok(counted);
        }
        let mut remembered = AnsweredOnce::default();
        let mut for_the_readers = Vec::new();
        for root in self.comments.pieces(&threads).await? {
            if root.visibility == Visibility::Readers
                && self
                    .comes_as_a_guest_as_remembered(&mut remembered, agent, &root.project)
                    .await?
            {
                for_the_readers.push(root.id);
            }
        }
        let seen = self
            .replies_seen_by_guest(for_the_readers.clone(), agent)
            .await?;
        for count in &mut counted {
            if let Subject::Comment(root) = &count.subject
                && for_the_readers.contains(root)
            {
                let seen = seen.get(root).copied().unwrap_or(0);
                count.submitted = seen;
                count.not_done = seen;
            }
        }

        Ok(counted)
    }

    /// The comments submitted where asked, in every copy, oldest first, and if asked only what is pending or done;
    /// a guest finds their own on the copy and the authors' comments for the readers, everyone's replies in the threads of their own,
    /// and in the thread of a comment for the readers their own replies and those that name them.
    /// Drafts are left out, as only their writers see them. At most `COUNTED_AT_ONCE` subjects and places are looked on at once,
    /// so the writing view asks only for those in sight, and at most `COUNTED_AT_ONCE` pieces are listed at once,
    /// whether or not a page of them is asked for.
    pub async fn submitted(
        &self,
        asked: &Asked,
        status: Option<Status>,
        page: &Page,
        agent: &Agent,
    ) -> Result<Vec<ListedComment>, CommentsError> {
        asked.assert_within_limit()?;
        page.assert_within_limit()?;
        let page = &page.as_asked();
        let read_as = self.readable(asked, agent).await?;
        let asked = &Asked {
            read_by: Some(agent.clone()),
            ..self.within_taken_in(asked).await?
        };
        let in_threads_alone = asked
            .subjects
            .as_ref()
            .is_some_and(|subjects| subjects.iter().all(Subject::is_comment));
        if read_as != ReadAs::Guest {
            return self
                .listed(self.comments.submitted(asked, status, page).await?)
                .await;
        }
        let found = match in_threads_alone {
            false => {
                let asked = Asked {
                    given_by: Some(vec![agent.clone()]),
                    visibilities_from_anyone: vec![Visibility::Readers],
                    ..asked.clone()
                };

                self.comments.submitted(&asked, status, page).await?
            }
            true => {
                let mut seen = Vec::new();
                for piece in self.comments.submitted(asked, status, page).await? {
                    if self.visible_to_guest(&piece, agent).await? {
                        seen.push(piece);
                    }
                }

                seen
            }
        };
        let listed = self.listed(found).await?;

        self.as_a_guest_sees_them(listed, agent).await
    }

    /// The pieces asked for by their ids, in the order asked, as the agent finds them:
    /// one not there for them, gone, someone else's draft or in a project they may not read, is left out.
    /// Whoever follows the comments live asks so for the pieces they heard changed, which they hear once the list shows them,
    /// so they are read from the list, all of them together. At most `COUNTED_AT_ONCE` are asked for at once.
    pub async fn pieces(
        &self,
        ids: &[String],
        agent: &Agent,
    ) -> Result<Vec<ListedComment>, CommentsError> {
        limit::assert_within(ids.len())?;
        let asked: Vec<CommentId> = ids
            .iter()
            .filter_map(|id| CommentId::from_str(id).ok())
            .collect();
        let mut kept: HashMap<CommentId, CataloguedComment> = self
            .comments
            .pieces(&asked)
            .await?
            .into_iter()
            .map(|piece| (piece.id, piece))
            .collect();
        let mut remembered = AnsweredOnce::default();
        let mut found = Vec::new();
        let mut as_a_guest = false;
        for id in asked {
            let Some(piece) = kept.remove(&id) else {
                continue;
            };
            if !piece.is_found_by(agent) {
                continue;
            }
            let comes_as_a_guest = self
                .comes_as_a_guest_as_remembered(&mut remembered, agent, &piece.project)
                .await?;
            let visible = match agent {
                Agent::Guest(_) | Agent::Account(_) => {
                    !comes_as_a_guest || self.visible_to_guest(&piece, agent).await?
                }
                Agent::Local | Agent::System => {
                    self.may_read_as_remembered(&mut remembered, agent, &piece.project)
                        .await?
                }
            };
            if visible {
                as_a_guest |= comes_as_a_guest;
                found.push(piece);
            }
        }
        let found = self.waited_on_if_in_the_trash(found, agent).await?;
        let listed = self.listed(found).await?;

        match as_a_guest {
            true => self.as_a_guest_sees_them(listed, agent).await,
            false => Ok(listed),
        }
    }

    /// The pieces found, leaving out those in the trash that no reply the agent sees waits on, as the listings do.
    async fn waited_on_if_in_the_trash(
        &self,
        found: Vec<CataloguedComment>,
        agent: &Agent,
    ) -> Result<Vec<CataloguedComment>, CommentsError> {
        let trashed: Vec<Subject> = found
            .iter()
            .filter(|piece| piece.in_the_trash)
            .map(|piece| Subject::Comment(piece.id))
            .collect();
        if trashed.is_empty() {
            return Ok(found);
        }
        let waited_on: HashSet<CommentId> = self
            .comments
            .counted_on(&trashed, agent)
            .await?
            .into_iter()
            .filter(|counted| counted.submitted > 0)
            .filter_map(|counted| match counted.subject {
                Subject::Comment(piece) => Some(piece),
                Subject::ReadingCopy(_) | Subject::LiveWork(_) => None,
            })
            .collect();

        Ok(found
            .into_iter()
            .filter(|piece| !piece.in_the_trash || waited_on.contains(&piece.id))
            .collect())
    }

    /// Whoever gave comments in a project, in every copy of it, in the order they first submitted any, each with their name where it is known.
    pub async fn givers_in(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Vec<Giver>, CommentsError> {
        let project = ProjectLink::from(project);
        self.assert_may_read(agent, &project).await?;
        let givers = self.comments.givers_in(&project).await?;
        let names = self.names_of(givers.iter()).await?;

        Ok(givers
            .into_iter()
            .map(|agent| Giver {
                name: names.of(&agent),
                agent,
            })
            .collect())
    }

    /// Whom comments in a project may mention, for whoever may read it: its members, and on a reading copy of it
    /// whoever may be mentioned there besides, by the names they go by, those whose name is not known left out,
    /// as nobody could pick them.
    pub async fn mentionable_in(
        &self,
        project: &str,
        on: Option<&Subject>,
        agent: &Agent,
    ) -> Result<Vec<Mentionable>, CommentsError> {
        let project = ProjectLink::from(project);
        self.assert_may_read(agent, &project).await?;
        let mut mentionable: Vec<Agent> = self
            .access
            .members_of(project.as_str())
            .await?
            .into_iter()
            .map(Agent::Account)
            .collect();
        if let Some(on) = on {
            let besides = self.givers_to_mention(&project, on, &mentionable).await?;
            mentionable.extend(besides);
        }
        let names = self.names_of(mentionable.iter()).await?;

        Ok(mentionable
            .into_iter()
            .filter_map(|who| names.of(&who).map(|name| Mentionable { who, name }))
            .collect())
    }

    /// The reading copy a subject lies in: the copy itself or, for a thread, that of the comment it hangs off.
    pub(crate) async fn reading_copy_beneath(
        &self,
        on: &Subject,
    ) -> Result<Option<ReadingCopyLink>, CommentsError> {
        Ok(match on {
            Subject::ReadingCopy(copy) => Some(copy.clone()),
            Subject::Comment(root) => self
                .comments
                .piece(None, root)
                .await?
                .and_then(|root| crate::comments::reading_copy_of(&root.about)),
            Subject::LiveWork(_) => None,
        })
    }

    /// The accounts among those mentioned that may not read the project, and so read it as guests,
    /// with the reading copy the subject lies in, shared with them; none where every one may, or the subject lies in no copy.
    pub(crate) async fn mentioned_as_guests(
        &self,
        mentioned: &[Mentioned],
        project: &ProjectLink,
        on: &Subject,
    ) -> Result<Option<MentionedAsGuests>, CommentsError> {
        let mut accounts = Vec::new();
        for who in mentioned {
            if let Mentioned::Account(account) = who
                && self.may_not_read(&Agent::from(who), project).await?
            {
                accounts.push(account.clone());
            }
        }
        if accounts.is_empty() {
            return Ok(None);
        }

        Ok(self
            .reading_copy_beneath(on)
            .await?
            .map(|copy| MentionedAsGuests {
                accounts,
                subject: SharedSubject::ReadingCopy(copy),
            }))
    }

    /// Who may be mentioned on a subject besides the project's members: whoever gave comments on the open reading copy
    /// of the project it lies in, the copy itself or, for a thread, that of the comment it hangs off,
    /// and in a thread whoever replied there, as a guest may have only replied to a comment for the readers;
    /// an account outside the project as itself, a guest only where whom the project knows them as consents
    /// to be told of mentions by mail; in the order of their ids. On a copy closed, or of another project, nobody.
    pub(crate) async fn givers_to_mention(
        &self,
        project: &ProjectLink,
        on: &Subject,
        members: &[Agent],
    ) -> Result<Vec<Agent>, CommentsError> {
        let Some(copy) = self.reading_copy_beneath(on).await? else {
            return Ok(Vec::new());
        };
        let open = self
            .known_reading_copies(None, std::slice::from_ref(&copy))
            .await?
            .remove(&copy)
            .is_some_and(|known| &known.project == project && known.is_open_at(self.clock.now()));
        if !open {
            return Ok(Vec::new());
        }
        let mut givers = self.comments.givers_on(&Subject::ReadingCopy(copy)).await?;
        if on.is_comment() {
            givers.extend(self.comments.givers_on(on).await?);
        }
        let mut givers: Vec<Agent> = givers
            .into_iter()
            .filter(|giver| !members.contains(giver))
            .collect();
        givers.sort_by_key(ToString::to_string);
        givers.dedup();
        let guests: Vec<GuestId> = givers
            .iter()
            .filter_map(|giver| match giver {
                Agent::Guest(guest) => Some(guest.clone()),
                Agent::Account(_) | Agent::Local | Agent::System => None,
            })
            .collect();
        let consenting = self.project_guests.told_of_mentions_among(&guests).await?;
        let mut besides: Vec<Agent> = givers
            .into_iter()
            .filter(|giver| match giver {
                Agent::Account(_) => true,
                Agent::Guest(guest) => consenting.contains(guest),
                Agent::Local | Agent::System => false,
            })
            .collect();
        besides.sort_by_key(ToString::to_string);

        Ok(besides)
    }

    /// How many comments given where asked is pending, not done yet: on each scene and section, and in all.
    pub async fn pending(&self, asked: &Asked, agent: &Agent) -> Result<Pending, CommentsError> {
        asked.assert_within_limit()?;
        self.assert_may_count_pending(asked, agent).await?;
        let asked = &self.within_taken_in(asked).await?;

        let asked = &Asked {
            read_by: Some(agent.clone()),
            ..asked.clone()
        };

        Ok(self.comments.pending(asked).await?)
    }
}
