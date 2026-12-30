use std::sync::Arc;

use clock::Clock;
use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, Standing, Version,
};
use limits::{Admission, RateLimit, Throttles, TriesLimit};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::catalog::InvitationSummary;
use crate::error::InvitationsError;
use crate::id::InvitationId;
use crate::invitation::{DeclineReason, Invitation, InvitationCommand, InvitationEvent, Outcome};
use crate::scope::Scope;
use crate::token::{InvitationToken, TokenKey};

const INVITING: &str = "inviting";
/// How often one address may be invited before each further time waits, doubling up to an hour.
/// The operator may set how many are free, as `[limits.tries] inviting_an_address`.
pub const INVITING_AN_ADDRESS: TriesLimit = TriesLimit::free(3);
const INVITING_BY: &str = "inviting-by";

/// How many invitations one account may issue in each stretch of time, unless the operator
/// says otherwise.
pub const INVITING_ALLOWED: RateLimit = RateLimit::hourly(20);

#[derive(Clone)]
pub struct InvitationService {
    events: Arc<EventSourcingService<Invitation>>,
    throttles: Arc<dyn Throttles>,
    clock: Arc<dyn Clock>,
    allowed: RateLimit,
    inviting_an_address: TriesLimit,
}

impl InvitationService {
    pub fn new(
        store: Arc<dyn EventStore<InvitationEvent>>,
        throttles: Arc<dyn Throttles>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            throttles,
            clock,
            allowed: INVITING_ALLOWED,
            inviting_an_address: INVITING_AN_ADDRESS,
        }
    }

    /// Forgets whole the invitations that ended before the time given, at most `at_most` of them,
    /// and tells how many it looked at.
    pub async fn forget_ended_before(
        &self,
        transactions: &dyn Transactions,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, InvitationsError> {
        Ok(self
            .events
            .forget_ended_before(transactions, before, at_most)
            .await?)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn issue(
        &self,
        transaction: &mut Transaction,
        key: &TokenKey,
        to: &EmailAddress,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
        agent: &Agent,
    ) -> Result<InvitationSummary, InvitationsError> {
        let now = self.clock.now();
        let id = InvitationId::generate(now);
        let until = now + Invitation::LASTS;
        let token = InvitationToken::derived(key, &id);
        self.events
            .begin(
                transaction,
                &AggregateId::from(&id),
                InvitationCommand::Issue {
                    to: to.clone(),
                    token: token.clone(),
                    until,
                    scope: scope.clone(),
                    by_an_operator,
                    for_account: for_account.clone(),
                },
                agent,
            )
            .await?;

        let summary = InvitationSummary {
            id,
            version: Version::of(1),
            to: to.clone(),
            digest: token.digest(),
            scope,
            for_account,
            issued_by: match agent {
                Agent::Account(account) => Some(account.clone()),
                _ => None,
            },
            issued_at: now,
            until,
            outcome: Outcome::Open,
            retire_after: until + InvitationSummary::EXPIRED_LISTED_FOR,
        };

        Ok(summary)
    }

    pub async fn latest(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
    ) -> Result<Standing<Invitation>, InvitationsError> {
        Ok(self
            .events
            .latest(within, &AggregateId::from(invitation))
            .await?)
    }

    /// The invitation as it stands, or none if nothing was ever recorded of it.
    pub async fn latest_if_any(
        &self,
        within: Option<&mut Transaction>,
        invitation: &InvitationId,
    ) -> Result<Option<Standing<Invitation>>, InvitationsError> {
        Ok(self
            .events
            .latest_if_any(within, &AggregateId::from(invitation))
            .await?)
    }

    /// The ids of every invitation recorded, after `after`, in the order of their ids' bytes.
    pub async fn ids_after(
        &self,
        after: Option<&InvitationId>,
        at_most: u64,
    ) -> Result<Vec<InvitationId>, InvitationsError> {
        let after = after.map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    pub async fn withdraw(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), InvitationsError> {
        self.carry_out(
            transaction,
            invitation,
            InvitationCommand::Withdraw,
            expected,
            agent,
        )
        .await
    }

    pub async fn retire(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        agent: &Agent,
    ) -> Result<(), InvitationsError> {
        self.carry_out(
            transaction,
            invitation,
            InvitationCommand::Retire,
            None,
            agent,
        )
        .await?;
        let aggregate = AggregateId::from(invitation);
        self.events.compact(transaction, &aggregate, agent).await?;
        self.events
            .forget_published(transaction, &aggregate)
            .await?;

        Ok(())
    }

    pub async fn accept(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        agent: &Agent,
    ) -> Result<(), InvitationsError> {
        self.carry_out(
            transaction,
            invitation,
            InvitationCommand::Accept,
            None,
            agent,
        )
        .await
    }

    pub async fn decline(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        reason: DeclineReason,
        agent: &Agent,
    ) -> Result<(), InvitationsError> {
        self.carry_out(
            transaction,
            invitation,
            InvitationCommand::Decline { reason },
            None,
            agent,
        )
        .await
    }

    async fn carry_out(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        command: InvitationCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), InvitationsError> {
        self.events
            .execute_at(
                transaction,
                &AggregateId::from(invitation),
                expected,
                command,
                agent,
            )
            .await?;

        Ok(())
    }

    pub fn limiting(self, allowed: RateLimit) -> Self {
        Self { allowed, ..self }
    }

    pub fn limiting_inviting_an_address(self, inviting_an_address: TriesLimit) -> Self {
        Self {
            inviting_an_address,
            ..self
        }
    }

    /// Refuses an invitation that may not be issued now.
    /// Only a few invitations may be issued to the same address.
    /// The same account may only issue so many in each stretch of time.
    /// This stops anyone from mailing strangers in bulk through invitations.
    pub async fn assert_admitted(
        &self,
        to: &EmailAddress,
        by: &Agent,
    ) -> Result<(), InvitationsError> {
        let now = self.clock.now();
        if let Admission::Wait(wait) = self
            .throttles
            .admit(INVITING, to.as_str(), self.inviting_an_address, now)
            .await?
        {
            return Err(InvitationsError::Throttled { wait });
        }
        if let Agent::Account(account) = by {
            let (this_stretch, left) =
                limits::stretch_of(&account.to_string(), now, self.allowed.per);
            if let Admission::Wait(_) = self
                .throttles
                .admit(
                    INVITING_BY,
                    &this_stretch,
                    TriesLimit::capped(self.allowed.most),
                    now,
                )
                .await?
            {
                return Err(InvitationsError::Throttled { wait: left });
            }
        }

        Ok(())
    }
}
