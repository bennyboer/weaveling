use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateType, Event, EventMetadata, EventName, Version,
};
use thiserror::Error;
use time::{Duration, OffsetDateTime};

use crate::scope::Scope;
use crate::token::{InvitationToken, InvitationTokenDigest};

pub const KIND: AggregateType = AggregateType::of("invitation");

const ISSUED: EventName = EventName::of("ISSUED");
const ACCEPTED: EventName = EventName::of("ACCEPTED");
const WITHDRAWN: EventName = EventName::of("WITHDRAWN");
const DECLINED: EventName = EventName::of("DECLINED");
const RETIRED: EventName = EventName::of("RETIRED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitationCommand {
    Issue {
        to: EmailAddress,
        token: InvitationToken,
        until: OffsetDateTime,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
    },
    Accept,
    Withdraw,
    Decline {
        reason: DeclineReason,
    },
    Retire,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitationEvent {
    /// The link's token is carried as it is issued, so it is published with it,
    /// and is never stored: read back, it is none, and only its digest is kept.
    /// An invitation made for an account picked by its name names it, and its address is never told.
    Issued {
        to: EmailAddress,
        digest: InvitationTokenDigest,
        token: Option<InvitationToken>,
        until: OffsetDateTime,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
    },
    Accepted {
        scope: Scope,
    },
    Withdrawn,
    Declined {
        reason: DeclineReason,
    },
    Retired,
    Snapshotted {
        to: EmailAddress,
        digest: InvitationTokenDigest,
        scope: Scope,
        by_an_operator: bool,
        for_account: Option<AccountId>,
        issued_by: Option<AccountId>,
        issued_at: OffsetDateTime,
        until: OffsetDateTime,
        outcome: Outcome,
        settled_at: Option<OffsetDateTime>,
        retired: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Accepted,
    Withdrawn,
    Declined(DeclineReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclineReason {
    AddressHasAccount,
    TurnedDown,
}

/// Personal data: the address it went to, and the account that issued it.
/// Kept so that the invited person can take it up, and to show how it stands.
/// Cleaned up: `retire-due-invitations` retires it after a while.
/// That is a month after it runs out or is declined.
/// An accepted or withdrawn one retires a day later, but never before it runs out.
/// Retiring replaces the address and compacts the events into one snapshot.
/// That snapshot still names the issuing account,
/// until `forget-ended-invitations` forgets it 90 days after the invitation was retired.
/// `withdraw-invitations-of-deleted-project` withdraws the invitations into a deleted project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    to: EmailAddress,
    digest: InvitationTokenDigest,
    scope: Scope,
    by_an_operator: bool,
    for_account: Option<AccountId>,
    issued_by: Option<AccountId>,
    issued_at: OffsetDateTime,
    until: OffsetDateTime,
    outcome: Outcome,
    settled_at: Option<OffsetDateTime>,
    retired: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvitationError {
    #[error("an invitation must be issued before anything else can happen to it")]
    NotIssuedYet,
    #[error("an invitation is issued once")]
    AlreadyIssued,
    #[error("this invitation was taken up already")]
    AlreadyAccepted,
    #[error("this invitation was withdrawn")]
    Withdrawn,
    #[error("this invitation was declined, its address having an account already")]
    Declined,
}

impl Invitation {
    pub const LASTS: Duration = Duration::days(7);

    pub fn to(&self) -> &EmailAddress {
        &self.to
    }

    pub fn digest(&self) -> &InvitationTokenDigest {
        &self.digest
    }

    pub fn scope(&self) -> &Scope {
        &self.scope
    }

    /// The account it was made for, where the inviter picked it by its name; its address is then never told.
    pub fn for_account(&self) -> Option<&AccountId> {
        self.for_account.as_ref()
    }

    pub fn is_by_an_operator(&self) -> bool {
        self.by_an_operator
    }

    pub fn issued_by(&self) -> Option<&AccountId> {
        self.issued_by.as_ref()
    }

    pub fn issued_at(&self) -> OffsetDateTime {
        self.issued_at
    }

    pub fn settled_at(&self) -> Option<OffsetDateTime> {
        self.settled_at
    }

    pub fn is_retired(&self) -> bool {
        self.retired
    }

    fn settle(&mut self, outcome: Outcome, metadata: &EventMetadata) {
        self.outcome = outcome;
        self.settled_at = Some(metadata.occurred_at);
    }

    pub fn until(&self) -> OffsetDateTime {
        self.until
    }

    pub fn outcome(&self) -> Outcome {
        self.outcome
    }

    pub fn is_expired(&self, now: OffsetDateTime) -> bool {
        now > self.until()
    }
}

impl Event for InvitationEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Issued { .. } => ISSUED,
            Self::Accepted { .. } => ACCEPTED,
            Self::Withdrawn => WITHDRAWN,
            Self::Declined { .. } => DECLINED,
            Self::Retired => RETIRED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Invitation {
    type Command = InvitationCommand;
    type Event = InvitationEvent;
    type Error = InvitationError;

    const KIND: AggregateType = KIND;

    fn begin(
        command: InvitationCommand,
        _agent: &Agent,
    ) -> Result<Vec<InvitationEvent>, InvitationError> {
        match command {
            InvitationCommand::Issue {
                to,
                token,
                until,
                scope,
                by_an_operator,
                for_account,
            } => Ok(vec![InvitationEvent::Issued {
                to,
                digest: token.digest(),
                token: Some(token),
                until,
                scope,
                by_an_operator,
                for_account,
            }]),
            InvitationCommand::Accept
            | InvitationCommand::Withdraw
            | InvitationCommand::Decline { .. }
            | InvitationCommand::Retire => Err(InvitationError::NotIssuedYet),
        }
    }

    fn from_first(event: &InvitationEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            InvitationEvent::Issued {
                to,
                digest,
                until,
                scope,
                by_an_operator,
                for_account,
                ..
            } => Some(Self {
                to: to.clone(),
                digest: digest.clone(),
                scope: scope.clone(),
                by_an_operator: *by_an_operator,
                for_account: for_account.clone(),
                issued_by: match &metadata.agent {
                    Agent::Account(account) => Some(account.clone()),
                    _ => None,
                },
                issued_at: metadata.occurred_at,
                until: *until,
                outcome: Outcome::Open,
                settled_at: None,
                retired: false,
            }),
            InvitationEvent::Snapshotted {
                to,
                digest,
                scope,
                by_an_operator,
                for_account,
                issued_by,
                issued_at,
                until,
                outcome,
                settled_at,
                retired,
            } => Some(Self {
                to: to.clone(),
                digest: digest.clone(),
                scope: scope.clone(),
                by_an_operator: *by_an_operator,
                for_account: for_account.clone(),
                issued_by: issued_by.clone(),
                issued_at: *issued_at,
                until: *until,
                outcome: *outcome,
                settled_at: *settled_at,
                retired: *retired,
            }),
            InvitationEvent::Accepted { .. }
            | InvitationEvent::Withdrawn
            | InvitationEvent::Declined { .. }
            | InvitationEvent::Retired => None,
        }
    }

    fn decide(
        &self,
        command: InvitationCommand,
        _agent: &Agent,
    ) -> Result<Vec<InvitationEvent>, InvitationError> {
        match (command, self.outcome) {
            (InvitationCommand::Issue { .. }, _) => Err(InvitationError::AlreadyIssued),
            (InvitationCommand::Retire, _) => {
                if self.retired {
                    return Ok(vec![]);
                }

                Ok(vec![InvitationEvent::Retired])
            }
            (_, Outcome::Accepted) => Err(InvitationError::AlreadyAccepted),
            (InvitationCommand::Withdraw, Outcome::Withdrawn | Outcome::Declined(_)) => Ok(vec![]),
            (InvitationCommand::Decline { .. }, Outcome::Declined(_)) => Ok(vec![]),
            (InvitationCommand::Decline { .. }, Outcome::Withdrawn) => {
                Err(InvitationError::Withdrawn)
            }
            (InvitationCommand::Decline { reason }, Outcome::Open) => {
                Ok(vec![InvitationEvent::Declined { reason }])
            }
            (InvitationCommand::Accept, Outcome::Declined(_)) => Err(InvitationError::Declined),
            (InvitationCommand::Withdraw, Outcome::Open) => Ok(vec![InvitationEvent::Withdrawn]),
            (InvitationCommand::Accept, Outcome::Withdrawn) => Err(InvitationError::Withdrawn),
            (InvitationCommand::Accept, Outcome::Open) => Ok(vec![InvitationEvent::Accepted {
                scope: self.scope.clone(),
            }]),
        }
    }

    fn apply(&mut self, event: &InvitationEvent, metadata: &EventMetadata) {
        match event {
            InvitationEvent::Issued { .. } => {}
            InvitationEvent::Accepted { .. } => self.settle(Outcome::Accepted, metadata),
            InvitationEvent::Withdrawn => self.settle(Outcome::Withdrawn, metadata),
            InvitationEvent::Declined { reason } => {
                self.settle(Outcome::Declined(*reason), metadata)
            }
            InvitationEvent::Retired => {
                self.retired = true;
                self.to = gone_address();
            }
            InvitationEvent::Snapshotted {
                to,
                digest,
                scope,
                by_an_operator,
                for_account,
                issued_by,
                issued_at,
                until,
                outcome,
                settled_at,
                retired,
            } => {
                self.to = to.clone();
                self.digest = digest.clone();
                self.scope = scope.clone();
                self.by_an_operator = *by_an_operator;
                self.for_account = for_account.clone();
                self.issued_by = issued_by.clone();
                self.issued_at = *issued_at;
                self.until = *until;
                self.outcome = *outcome;
                self.settled_at = *settled_at;
                self.retired = *retired;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.retired
    }

    fn snapshot(&self) -> InvitationEvent {
        InvitationEvent::Snapshotted {
            to: self.to.clone(),
            digest: self.digest.clone(),
            scope: self.scope.clone(),
            by_an_operator: self.by_an_operator,
            for_account: self.for_account.clone(),
            issued_by: self.issued_by.clone(),
            issued_at: self.issued_at,
            until: self.until,
            outcome: self.outcome,
            settled_at: self.settled_at,
            retired: self.retired,
        }
    }
}

fn gone_address() -> EmailAddress {
    EmailAddress::new("deleted@invitation.invalid").expect("a plain address")
}
