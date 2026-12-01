use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use projects_contract::context;
use thiserror::Error;
use time::OffsetDateTime;

use crate::id::GuestInvitationId;
use crate::secrets::{LinkToken, PasswordDigest};
use crate::subject::{ProjectLink, Subject};

pub const KIND: AggregateType = AggregateType::of("guest-invitation");

const ISSUED: EventName = EventName::of("ISSUED");
const WITHDRAWN: EventName = EventName::of("WITHDRAWN");
const DELETED: EventName = EventName::of("DELETED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

impl From<&GuestInvitationId> for AggregateId {
    fn from(id: &GuestInvitationId) -> Self {
        AggregateId::from(id.to_string())
    }
}

/// What an invitation is for, in the words of whoever issued it: never blank, on one line, and short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Purpose(String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvalidPurpose {
    #[error("what an invitation is for says something")]
    Blank,
    #[error("what an invitation is for is at most {max} characters, got {actual}")]
    TooLong { max: usize, actual: usize },
    #[error("what an invitation is for holds no control characters")]
    ControlCharacter,
}

/// An invitation issued: what it lets guests read, in which project, who issued it, what it is for,
/// the token its link ends with, how many may join through it at most, none for anyone,
/// and the digest of the password it asks, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issuing {
    pub subject: Subject,
    pub project: ProjectLink,
    /// The account that issued it, so whoever follows its link is told who shares it.
    pub issued_by: Option<AccountId>,
    pub purpose: Purpose,
    pub token: LinkToken,
    pub at_most: Option<u32>,
    pub password: Option<PasswordDigest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestInvitationCommand {
    Issue(Issuing),
    Withdraw,
    /// Deletes it, once what it invites to is gone; it is forgotten whole a while later.
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestInvitationEvent {
    Issued(Issuing),
    Withdrawn,
    Deleted,
    Snapshotted {
        issued: Issuing,
        issued_at: OffsetDateTime,
        withdrawn_at: Option<OffsetDateTime>,
        deleted_at: Option<OffsetDateTime>,
    },
}

/// An invitation for guests: people outside a subject's project follow its link to join, then read the subject
/// and comment on it; it says what it is for, may let only so many join and ask a password, until it is withdrawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestInvitation {
    issued: Issuing,
    issued_at: OffsetDateTime,
    withdrawn_at: Option<OffsetDateTime>,
    deleted_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuestInvitationRefused {
    #[error("an invitation is issued once")]
    AlreadyIssued,
    #[error("an invitation is issued before it is withdrawn")]
    NotIssuedYet,
}

impl Purpose {
    pub const MAX_CHARS: usize = 120;

    pub fn new(raw: &str) -> Result<Self, InvalidPurpose> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(InvalidPurpose::Blank);
        }
        if trimmed.chars().any(char::is_control) {
            return Err(InvalidPurpose::ControlCharacter);
        }
        let actual = trimmed.chars().count();
        if actual > Self::MAX_CHARS {
            return Err(InvalidPurpose::TooLong {
                max: Self::MAX_CHARS,
                actual,
            });
        }

        Ok(Self(trimmed.to_owned()))
    }

    pub fn kept(purpose: String) -> Self {
        Self(purpose)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl GuestInvitation {
    pub fn issued(&self) -> &Issuing {
        &self.issued
    }

    pub fn issued_at(&self) -> OffsetDateTime {
        self.issued_at
    }

    pub fn withdrawn_at(&self) -> Option<OffsetDateTime> {
        self.withdrawn_at
    }

    pub fn deleted_at(&self) -> Option<OffsetDateTime> {
        self.deleted_at
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    /// Whether its link still lets anyone join: neither withdrawn nor deleted.
    pub fn works(&self) -> bool {
        self.withdrawn_at.is_none() && !self.is_deleted()
    }
}

impl Event for GuestInvitationEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Issued(_) => ISSUED,
            Self::Withdrawn => WITHDRAWN,
            Self::Deleted => DELETED,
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

impl Aggregate for GuestInvitation {
    type Command = GuestInvitationCommand;
    type Event = GuestInvitationEvent;
    type Error = GuestInvitationRefused;

    const KIND: AggregateType = KIND;

    fn begin(
        command: GuestInvitationCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestInvitationEvent>, GuestInvitationRefused> {
        match command {
            GuestInvitationCommand::Issue(issuing) => {
                Ok(vec![GuestInvitationEvent::Issued(issuing)])
            }
            GuestInvitationCommand::Withdraw | GuestInvitationCommand::Delete => {
                Err(GuestInvitationRefused::NotIssuedYet)
            }
        }
    }

    fn from_first(event: &GuestInvitationEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            GuestInvitationEvent::Issued(issued) => Some(Self {
                issued: issued.clone(),
                issued_at: metadata.occurred_at,
                withdrawn_at: None,
                deleted_at: None,
            }),
            GuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                withdrawn_at,
                deleted_at,
            } => Some(Self {
                issued: issued.clone(),
                issued_at: *issued_at,
                withdrawn_at: *withdrawn_at,
                deleted_at: *deleted_at,
            }),
            GuestInvitationEvent::Withdrawn | GuestInvitationEvent::Deleted => None,
        }
    }

    fn decide(
        &self,
        command: GuestInvitationCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestInvitationEvent>, GuestInvitationRefused> {
        match command {
            GuestInvitationCommand::Issue(_) => Err(GuestInvitationRefused::AlreadyIssued),
            GuestInvitationCommand::Withdraw if !self.works() => Ok(Vec::new()),
            GuestInvitationCommand::Withdraw => Ok(vec![GuestInvitationEvent::Withdrawn]),
            GuestInvitationCommand::Delete if self.is_deleted() => Ok(Vec::new()),
            GuestInvitationCommand::Delete => Ok(vec![GuestInvitationEvent::Deleted]),
        }
    }

    fn apply(&mut self, event: &GuestInvitationEvent, metadata: &EventMetadata) {
        match event {
            GuestInvitationEvent::Issued(_) => {}
            GuestInvitationEvent::Withdrawn => self.withdrawn_at = Some(metadata.occurred_at),
            GuestInvitationEvent::Deleted => self.deleted_at = Some(metadata.occurred_at),
            GuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                withdrawn_at,
                deleted_at,
            } => {
                self.issued = issued.clone();
                self.issued_at = *issued_at;
                self.withdrawn_at = *withdrawn_at;
                self.deleted_at = *deleted_at;
            }
        }
    }

    fn snapshot(&self) -> GuestInvitationEvent {
        GuestInvitationEvent::Snapshotted {
            issued: self.issued.clone(),
            issued_at: self.issued_at,
            withdrawn_at: self.withdrawn_at,
            deleted_at: self.deleted_at,
        }
    }

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.issued.project.to_string())
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::AggregateContext;

    use super::*;
    use crate::subject::ReadingCopyLink;

    fn ada() -> Agent {
        Agent::Account(AccountId::from("account_ada"))
    }

    fn issuing() -> Issuing {
        Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            purpose: Purpose::new("For Lena").expect("a purpose is fine"),
            token: LinkToken::kept("token".to_owned()),
            at_most: Some(1),
            password: None,
        }
    }

    fn at(seconds: i64) -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("guest_invitation_1".to_owned()),
            kind: KIND,
            version: Version::of(1),
            occurred_at: clock::at(seconds),
            agent: ada(),
            context: AggregateContext::default(),
            is_snapshot: false,
        }
    }

    fn an_invitation() -> GuestInvitation {
        GuestInvitation::from_first(&GuestInvitationEvent::Issued(issuing()), &at(1_000))
            .expect("an invitation begins when issued")
    }

    #[test]
    fn an_invitation_is_issued_once_and_withdrawn_once() {
        // expect: issuing issues it
        assert_eq!(
            GuestInvitation::begin(GuestInvitationCommand::Issue(issuing()), &ada()),
            Ok(vec![GuestInvitationEvent::Issued(issuing())])
        );
        // and: an invitation issued is not issued again
        assert_eq!(
            an_invitation().decide(GuestInvitationCommand::Issue(issuing()), &ada()),
            Err(GuestInvitationRefused::AlreadyIssued)
        );

        // when: it is withdrawn
        let mut invitation = an_invitation();
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Withdraw, &ada()),
            Ok(vec![GuestInvitationEvent::Withdrawn])
        );
        invitation.apply(&GuestInvitationEvent::Withdrawn, &at(2_000));

        // then: it works no more, and withdrawing it again changes nothing
        assert!(!invitation.works());
        assert_eq!(invitation.withdrawn_at(), Some(clock::at(2_000)));
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Withdraw, &ada()),
            Ok(vec![])
        );
    }

    #[test]
    fn an_invitation_deleted_works_no_more_and_is_deleted_once() {
        // given: an invitation
        let mut invitation = an_invitation();

        // when: it is deleted
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Delete, &Agent::System),
            Ok(vec![GuestInvitationEvent::Deleted])
        );
        invitation.apply(&GuestInvitationEvent::Deleted, &at(2_000));

        // then: its link works no more, and deleting or withdrawing it again changes nothing
        assert!(invitation.is_deleted());
        assert!(!invitation.works());
        for command in [
            GuestInvitationCommand::Delete,
            GuestInvitationCommand::Withdraw,
        ] {
            assert_eq!(invitation.decide(command, &Agent::System), Ok(vec![]));
        }
    }

    #[test]
    fn an_invitation_is_rebuilt_from_its_snapshot_as_it_was() {
        // given: an invitation withdrawn, then deleted
        let mut invitation = an_invitation();
        invitation.apply(&GuestInvitationEvent::Withdrawn, &at(2_000));
        invitation.apply(&GuestInvitationEvent::Deleted, &at(2_500));

        // when: it is rebuilt from its snapshot
        let rebuilt = GuestInvitation::from_first(&invitation.snapshot(), &at(3_000))
            .expect("a snapshot begins it");

        // then: it is as it was, in its project
        assert_eq!(rebuilt, invitation);
        assert_eq!(
            rebuilt.context().get(context::PROJECT),
            Some("project_loom")
        );
    }

    #[test]
    fn what_an_invitation_is_for_says_something_on_one_short_line() {
        // expect: trimmed
        assert_eq!(
            Purpose::new("  Beta readers ").map(|purpose| purpose.as_str().to_owned()),
            Ok("Beta readers".to_owned())
        );
        // and: refused when blank, broken or too long
        assert_eq!(Purpose::new(" "), Err(InvalidPurpose::Blank));
        assert_eq!(
            Purpose::new("Beta\nreaders"),
            Err(InvalidPurpose::ControlCharacter)
        );
        assert!(matches!(
            Purpose::new(&"a".repeat(Purpose::MAX_CHARS + 1)),
            Err(InvalidPurpose::TooLong { .. })
        ));
    }
}
