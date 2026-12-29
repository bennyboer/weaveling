use eventsourcing::{Agent, AggregateId};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::error::GuestsError;
use crate::guest::Through;
use crate::guest::{Guest, GuestCommand, Joiner};
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::subject::Subject;

/// Someone who joined a subject, as its owners and authors find them: their name, whether they joined with an account
/// or left an address to be reached by, what the link they came through was for, and when they joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedGuest {
    pub guest: GuestId,
    /// The name they go by, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub with_account: bool,
    pub left_email: bool,
    pub through: Through,
    pub joined_at: OffsetDateTime,
    /// When they were shut out; none while they are let in.
    pub shut_out_at: Option<OffsetDateTime>,
}

impl GuestsCore {
    /// Who joined a subject, for an owner or an author of its project, the first to join first;
    /// someone who may not read the project is told it is not there.
    pub async fn guests_on(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Vec<JoinedGuest>, GuestsError> {
        let known = self.known_subject(subject).await?;
        self.assert_owner_or_author_of_project(agent, &known.project, GuestsError::SubjectNotThere)
            .await?;

        let mut found = Vec::new();
        for joined in self.guests.guests_on(subject).await? {
            let name = match &joined.who {
                Joiner::Account(account) => self.accounts.names.name_of(account).await?,
                Joiner::Named { name, .. } => Some(name.as_str().to_owned()),
            };
            found.push(JoinedGuest {
                guest: joined.id,
                name,
                with_account: joined.who.account().is_some(),
                left_email: joined.who.email().is_some(),
                through: joined.through,
                joined_at: joined.joined_at,
                shut_out_at: joined.shut_out_at,
            });
        }

        Ok(found)
    }

    /// Shuts a guest out of what they joined, for an owner or an author of its project; one shut out already
    /// changes nothing. Their sessions let nobody act while they are shut out, and they do not come back.
    pub async fn shut_out(&self, guest: &str, agent: &Agent) -> Result<(), GuestsError> {
        self.carry_out_as_owner_or_author(guest, GuestCommand::ShutOut, agent)
            .await
    }

    /// Lets a guest shut out back in, for an owner or an author of what they joined; one let in already
    /// changes nothing.
    pub async fn let_back_in(&self, guest: &str, agent: &Agent) -> Result<(), GuestsError> {
        self.carry_out_as_owner_or_author(guest, GuestCommand::LetBackIn, agent)
            .await
    }

    /// Carries out a command on a guest as an owner or an author of the project of what they joined;
    /// a guest never heard of, or someone who may not read that project, finds no guest there.
    async fn carry_out_as_owner_or_author(
        &self,
        guest: &str,
        command: GuestCommand,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let id = guest
            .parse::<GuestId>()
            .map_err(|_| GuestsError::GuestNotThere)?;
        let standing = self.existing_guest(&id).await?;
        self.assert_owner_or_author_of_project(
            agent,
            &standing.joined().project,
            GuestsError::GuestNotThere,
        )
        .await?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.guest_events
                .execute(transaction, &AggregateId::from(&id), command.clone(), agent)
                .await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// The name a guest without an account goes by; none for an account, or a guest never heard of.
    pub async fn name_of_guest(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
    ) -> Result<Option<String>, GuestsError> {
        Ok(self
            .guest_events
            .latest_if_any(Some(&mut *transaction), &AggregateId::from(guest))
            .await?
            .and_then(|standing| {
                standing
                    .state
                    .joined()
                    .who
                    .name()
                    .map(|name| name.as_str().to_owned())
            }))
    }

    /// A guest as they stand; one never heard of is not there.
    pub(crate) async fn existing_guest(&self, guest: &GuestId) -> Result<Guest, GuestsError> {
        self.guest_events
            .latest_if_any(None, &AggregateId::from(guest))
            .await?
            .map(|standing| standing.state)
            .ok_or(GuestsError::GuestNotThere)
    }
}
