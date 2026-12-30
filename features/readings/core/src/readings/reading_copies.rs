use authorizing::Act;
use eventsourcing::{AccountId, Agent, AggregateId};
use limits::{Admission, Limit, RateLimit};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::catalog::ReadingCopySummary;
use crate::contents::Contents;
use crate::cutting;
use crate::error::ReadingsError;
use crate::id::ReadingCopyId;
use crate::link::{ProjectLink, ReadingCopyLink};
use crate::reading_copies::{ListedReadingCopy, Shared};
use crate::reading_copy::{ReadingCopy, ReadingCopyCommand, Times};
use crate::reading_copy_name::ReadingCopyName;
use crate::readings::ReadingsCore;
use crate::readings::guests;

/// How many reading copies one account may make in each stretch of time, unless the operator
/// says otherwise, so that an account taken over cannot fill the instance with copies of a work.
pub const MAKING_READING_COPIES_ALLOWED: RateLimit = RateLimit::hourly(30);

/// What the reading copies made are counted under, for each account and stretch of time.
pub(crate) const MAKING_READING_COPIES: &str = "making-reading-copies";

/// The reading copies of one project.
/// The operator may set it otherwise, as `[limits] reading_copies_each_project`.
pub const READING_COPIES_PER_PROJECT: Limit = Limit::of("reading copies of one project", 100);

impl ReadingsCore {
    /// Every reading copy of a project, newest first, for whoever may read the project.
    pub async fn copies_of(
        &self,
        project: &str,
        agent: &Agent,
    ) -> Result<Vec<ListedReadingCopy>, ReadingsError> {
        self.assert_may_read_project(project, agent).await?;

        let mut listed = self
            .listed(self.copies.copies_of(&ProjectLink::from(project)).await?)
            .await?;
        self.mark_who_may_change(&mut listed, agent).await?;

        Ok(listed)
    }

    /// Refuses a reading copy more than a project may have.
    /// The copies counted are those whose contents are kept, written with each copy made,
    /// so only two copies made at once may pass the limit.
    async fn assert_room_for_another(&self, project: &ProjectLink) -> Result<(), ReadingsError> {
        let held = self.reading_copy_contents.copies_of(project).await?.len();

        Ok(self.copies_each_project.assert_room_for(1, held)?)
    }

    /// Holds an account back once it made its copies of the hour.
    /// Nobody else makes copies often enough to be counted.
    async fn assert_may_make_another(&self, agent: &Agent) -> Result<(), ReadingsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };
        match self
            .making
            .admission_about(account.as_str(), self.clock.now())
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(ReadingsError::TooOften { wait }),
        }
    }

    /// Counts one reading copy an account made, once it is made, so a copy refused uses up nothing.
    async fn count_made(&self, agent: &Agent) -> Result<(), ReadingsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };

        Ok(self
            .making
            .count_about(account.as_str(), self.clock.now())
            .await?)
    }

    /// Makes a reading copy of the work as it is now, for any member of the project.
    /// Readers make copies too, as commenting on the live work makes one; only sharing a copy by a link is for authors.
    pub async fn make_copy(
        &self,
        project: &str,
        name: &str,
        shared: &Shared,
        open_until: Option<OffsetDateTime>,
        deleted_on: Option<OffsetDateTime>,
        agent: &Agent,
    ) -> Result<ListedReadingCopy, ReadingsError> {
        self.assert_may_read_project(project, agent).await?;
        let project = ProjectLink::from(project);
        self.assert_room_for_another(&project).await?;
        self.assert_may_make_another(agent).await?;
        let name = ReadingCopyName::new(name)?;
        let (contents, extent) = cutting::cut(self.work_as_it_is(project.clone()).await?, shared)
            .map_err(|_| ReadingsError::OutsideTheWork)?;
        let times = Times {
            open_until,
            deleted_on,
        };

        let copy = ReadingCopyId::generate(self.clock.now());
        let made = transactions::retrying!(&*self.transactions, |transaction| {
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&copy),
                    ReadingCopyCommand::Make {
                        project: project.clone(),
                        name: name.clone(),
                        extent,
                        times,
                        assets: contents.assets(),
                    },
                    agent,
                )
                .await?;
            self.reading_copy_contents
                .keep(transaction, &copy, &contents)
                .await?;
            self.standing_within(transaction, &copy).await
        })?;
        self.count_made(agent).await?;

        self.listed_for(made.ok_or(ReadingsError::ReadingCopyNotThere)?, agent)
            .await
    }

    /// Keeps a copy in its project's list as it now stands, or forgets it once it is deleted.
    /// It reads the copy's latest state, so a message that arrives late or twice changes nothing.
    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyId,
    ) -> Result<(), ReadingsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .events
                .latest(Some(&mut *transaction), &AggregateId::from(copy))
                .await?;
            if standing.state.is_deleted() {
                self.copies.forget(transaction, copy).await?;
                self.guest_access
                    .subject_gone(transaction, &guests::as_subject(copy), self.clock.now())
                    .await?;
            } else {
                self.copies
                    .remember(transaction, &ReadingCopySummary::of(*copy, &standing.state))
                    .await?;
            }

            Ok(())
        })
    }

    /// One reading copy with what it holds, for whoever may read the project it was made of.
    /// To anyone else it is not there.
    pub async fn reading_copy(
        &self,
        copy: &str,
        agent: &Agent,
    ) -> Result<(ListedReadingCopy, Contents), ReadingsError> {
        let (id, listed) = self.readable_copy(copy, agent).await?;
        let contents = self
            .reading_copy_contents
            .contents_of(&id)
            .await?
            .unwrap_or_else(|| Contents {
                project: listed.project.clone(),
                title: String::new(),
                language: None,
                parts: vec![],
            });

        Ok((listed, contents))
    }

    /// Renames a reading copy, for whoever made it or an owner of its project.
    pub async fn rename_copy(
        &self,
        copy: &str,
        name: &str,
        agent: &Agent,
    ) -> Result<ListedReadingCopy, ReadingsError> {
        let name = ReadingCopyName::new(name)?;

        self.changed_and_listed(copy, ReadingCopyCommand::Rename(name), agent)
            .await
    }

    /// Moves a reading copy's times later, for whoever made it or an owner of its project.
    /// Times earlier than they were, and an opening beyond the deletion, are refused.
    pub async fn extend_copy(
        &self,
        copy: &str,
        open_until: Option<OffsetDateTime>,
        deleted_on: Option<OffsetDateTime>,
        agent: &Agent,
    ) -> Result<ListedReadingCopy, ReadingsError> {
        self.changed_and_listed(
            copy,
            ReadingCopyCommand::Extend(Times {
                open_until,
                deleted_on,
            }),
            agent,
        )
        .await
    }

    /// Deletes a reading copy for good, with what it holds, for whoever made it or an owner of its project.
    pub async fn delete_copy(&self, copy: &str, agent: &Agent) -> Result<(), ReadingsError> {
        self.change_copy(copy, ReadingCopyCommand::Delete, agent)
            .await?;

        Ok(())
    }

    /// Changes a copy the agent may change, and answers it as it is listed now.
    async fn changed_and_listed(
        &self,
        copy: &str,
        command: ReadingCopyCommand,
        agent: &Agent,
    ) -> Result<ListedReadingCopy, ReadingsError> {
        let changed = self.change_copy(copy, command, agent).await?;

        self.listed_for(changed.ok_or(ReadingsError::ReadingCopyNotThere)?, agent)
            .await
    }

    /// Changes a copy the agent may change, and answers it as it now stands; one the change deleted is none.
    async fn change_copy(
        &self,
        copy: &str,
        command: ReadingCopyCommand,
        agent: &Agent,
    ) -> Result<Option<ReadingCopySummary>, ReadingsError> {
        let id = self.changeable_copy(copy, agent).await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.events
                .execute(transaction, &AggregateId::from(&id), command.clone(), agent)
                .await?;
            let standing = self.standing_within(transaction, &id).await?;
            if standing.is_none() {
                self.reading_copy_contents.forget(transaction, &id).await?;
            }

            Ok(standing)
        })
    }

    /// The ids of every reading copy recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn reading_copy_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<ReadingCopyId>, ReadingsError> {
        let after = after
            .map(str::parse::<ReadingCopyId>)
            .transpose()?
            .map(|last| AggregateId::from(&last));

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every reading copy catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<ReadingCopyId>, ReadingsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.copies.ids_after(after, at_most).await?)
    }

    /// How many reading copies are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, ReadingsError> {
        Ok(self.copies.count().await?)
    }

    /// Catalogues a reading copy again from its stream, for a rebuild.
    /// A reading copy whose stream is gone is forgotten, and no guest is let in to it any longer.
    pub async fn recatalogue(&self, reading_copy: &str) -> Result<(), ReadingsError> {
        let id: ReadingCopyId = reading_copy.parse()?;
        let recorded = self
            .events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.copies.forget(transaction, &id).await?;
                self.guest_access
                    .subject_gone(transaction, &guests::as_subject(&id), self.clock.now())
                    .await?;
            }

            Ok::<_, ReadingsError>(())
        })
    }

    /// The copy as it stands in the transaction that changed it; once deleted, none.
    async fn standing_within(
        &self,
        transaction: &mut Transaction,
        copy: &ReadingCopyId,
    ) -> Result<Option<ReadingCopySummary>, ReadingsError> {
        let standing = self
            .events
            .latest(Some(&mut *transaction), &AggregateId::from(copy))
            .await?;

        Ok((!standing.state.is_deleted()).then(|| ReadingCopySummary::of(*copy, &standing.state)))
    }

    /// The copy as listed for an agent who may read its project.
    /// To anyone else, and once it is deleted, it is not there.
    async fn readable_copy(
        &self,
        copy: &str,
        agent: &Agent,
    ) -> Result<(ReadingCopyId, ListedReadingCopy), ReadingsError> {
        let id = copy
            .parse::<ReadingCopyId>()
            .map_err(|_| ReadingsError::ReadingCopyNotThere)?;
        let standing = self
            .events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .ok_or(ReadingsError::ReadingCopyNotThere)?
            .state;
        if standing.is_deleted() || !self.may_read(agent, &id, &standing).await? {
            return Err(ReadingsError::ReadingCopyNotThere);
        }
        let listed = self
            .listed_for(ReadingCopySummary::of(id, &standing), agent)
            .await?;

        Ok((id, listed))
    }

    /// Whether the agent may read a copy: as its project allows, or let in to it as a guest,
    /// an account outside the project as much as someone without an account.
    async fn may_read(
        &self,
        agent: &Agent,
        id: &ReadingCopyId,
        copy: &ReadingCopy,
    ) -> Result<bool, ReadingsError> {
        if let Agent::Guest(_) = agent {
            return self.let_in_while_open(agent, id, copy).await;
        }

        Ok(self
            .may_read_project(copy.project().as_str(), agent)
            .await?
            || self.let_in_while_open(agent, id, copy).await?)
    }

    /// Whether the agent was let in to the copy as a guest and may still read it:
    /// once the copy closes, or while its project lies in the trash, nobody who came by a link reads it.
    async fn let_in_while_open(
        &self,
        agent: &Agent,
        id: &ReadingCopyId,
        copy: &ReadingCopy,
    ) -> Result<bool, ReadingsError> {
        if !copy.is_open_at(self.clock.now())
            || self
                .access
                .lies_in_the_trash(copy.project().as_str())
                .await?
        {
            return Ok(false);
        }

        Ok(self
            .guest_access
            .lets_in(None, agent, &guests::as_subject(id))
            .await?)
    }

    /// The copy, for an agent who may change it; a member who may not is refused.
    async fn changeable_copy(
        &self,
        copy: &str,
        agent: &Agent,
    ) -> Result<ReadingCopyId, ReadingsError> {
        let (id, listed) = self.readable_copy(copy, agent).await?;
        if !listed.may_change {
            return Err(ReadingsError::NotYours);
        }

        Ok(id)
    }

    async fn listed_for(
        &self,
        summary: ReadingCopySummary,
        agent: &Agent,
    ) -> Result<ListedReadingCopy, ReadingsError> {
        let mut listed = self.listed(vec![summary]).await?;
        self.mark_who_may_change(&mut listed, agent).await?;

        Ok(listed.remove(0))
    }

    /// Whoever made a copy may change it, and an owner of its project may change every copy of it.
    async fn mark_who_may_change(
        &self,
        listed: &mut [ListedReadingCopy],
        agent: &Agent,
    ) -> Result<(), ReadingsError> {
        let Some(project) = listed.first().map(|copy| copy.project.clone()) else {
            return Ok(());
        };
        let owner = self
            .authorizer
            .may(None, agent, Act::Manage, project.as_str())
            .await?;
        for copy in listed {
            copy.may_change = owner || &copy.made_by == agent;
        }

        Ok(())
    }

    /// Copies as their project's members find them listed, each named for whoever made it and open until its opening has passed.
    async fn listed(
        &self,
        summaries: Vec<ReadingCopySummary>,
    ) -> Result<Vec<ListedReadingCopy>, ReadingsError> {
        let makers: Vec<AccountId> = summaries
            .iter()
            .filter_map(|summary| match &summary.made_by {
                Agent::Account(account) => Some(account.clone()),
                _ => None,
            })
            .collect();
        let names = self.accounts.names.names_of(&makers).await?;
        let now = self.clock.now();

        Ok(summaries
            .into_iter()
            .map(|summary| ListedReadingCopy {
                copy: ReadingCopyLink::from(summary.copy.to_string()),
                project: summary.project,
                name: summary.name.to_string(),
                maker: match &summary.made_by {
                    Agent::Account(account) => names.get(account).cloned(),
                    _ => None,
                },
                made_by: summary.made_by,
                made_at: summary.made_at,
                extent: summary.extent,
                open_until: summary.times.open_until,
                deleted_on: summary.times.deleted_on,
                open: summary.times.open_until.is_none_or(|until| until > now),
                may_change: false,
            })
            .collect())
    }
}
