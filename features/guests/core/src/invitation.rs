use email::{AddressDigest, EmailAddress};
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use limits::Limit;
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;

use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};
use crate::secrets::{ForgetToken, LinkToken, PasswordDigest};
use crate::subject::{ProjectLink, Subject};

pub const KIND: AggregateType = AggregateType::of("guest-invitation");

/// How many may join by one link made for anyone.
pub const JOINING_BY_ONE_LINK: Limit = Limit::of("people joining by one link", 1_000);

const ISSUED: EventName = EventName::of("ISSUED");
const WITHDRAWN: EventName = EventName::of("WITHDRAWN");
const DELETED: EventName = EventName::of("DELETED");
const SHARED_AGAIN: EventName = EventName::of("SHARED_AGAIN");
const INVITING_AGAIN_PREVENTED: EventName = EventName::of("INVITING_AGAIN_PREVENTED");
const GUEST_JOINED: EventName = EventName::of("GUEST_JOINED");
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

/// Whom an invitation is meant for: whoever its link is passed on to by hand, told apart by what it is for
/// and perhaps letting only so many join; the one person at an address it is mailed to;
/// or an account, told by a notice, which alone may join through it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meant {
    ForAnyone {
        purpose: Purpose,
        at_most: Option<u32>,
    },
    ForAddress(EmailAddress),
    ForAccount(AccountId),
}

impl Meant {
    /// How many may join through it at most: one for an address or an account, none for anyone without a limit.
    pub fn at_most(&self) -> Option<u32> {
        match self {
            Self::ForAnyone { at_most, .. } => *at_most,
            Self::ForAddress(_) | Self::ForAccount(_) => Some(1),
        }
    }

    /// What tells it apart among the others: what it is for, the address or the account it was made for.
    pub fn named(&self) -> &str {
        match self {
            Self::ForAnyone { purpose, .. } => purpose.as_str(),
            Self::ForAddress(email) => email.as_str(),
            Self::ForAccount(account) => account.as_str(),
        }
    }
}

/// An invitation issued: what it lets guests read, in which project, who issued it, whom it is meant for,
/// the token its link ends with, the digest of the password it asks, if any, and what it shared as it was then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issuing {
    pub subject: Subject,
    pub project: ProjectLink,
    /// The account that issued it, so whoever follows its link is told who shares it.
    pub issued_by: Option<AccountId>,
    /// The version of the project's members the issuer's membership was last told at when it was issued.
    /// A leaving told at a higher version came after it, so it withdraws the invitation;
    /// one heard late, after they joined again, leaves the invitations issued since alone.
    pub issuer_membership_version: Option<Version>,
    pub meant: Meant,
    pub token: LinkToken,
    /// The token a mail forgets whoever it was meant for with; only for an invitation made for an address.
    pub forget_token: Option<ForgetToken>,
    pub password: Option<PasswordDigest>,
    pub shared_as: SharedAs,
    /// The language its mails go out in; only for an invitation made for an address.
    /// Shared again, it goes out in the same.
    pub language: Option<Language>,
    /// The known guest it was made for, where one was picked; only for an invitation made for an address.
    pub known: Option<InvitedKnownGuest>,
}

/// The known guest an invitation was made for, and whether the address it goes to may be told to the owners
/// and authors: only where they invited that address themselves, never where the guest gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitedKnownGuest {
    pub known: KnownProjectGuestId,
    pub address_told: bool,
}

/// What an invitation shared, as it was named and until when it was open for feedback when it was issued,
/// so whoever tells of it says so without asking again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedAs {
    pub name: String,
    pub open_until: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestInvitationCommand {
    Issue(Box<Issuing>),
    /// Lets a guest join through it, while it works and is not full.
    Admit(GuestId),
    Withdraw,
    /// Deletes it, once what it invites to is gone; it is forgotten whole a while later.
    Delete,
    /// Shares it again with whom it is meant for, while it lets someone in,
    /// telling what it shares as it is now.
    ShareAgain(SharedAs),
    /// Tells that the address it was meant for prevents its project from inviting it again,
    /// by the address's digest alone.
    PreventInvitingAgain(AddressDigest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestInvitationEvent {
    Issued(Issuing),
    GuestJoined(GuestId),
    Withdrawn,
    Deleted,
    /// It was shared again with whom it is meant for, as issued but for what it shares, told as it was then.
    SharedAgain(Issuing),
    /// The address it was meant for prevents its project from inviting it again, told by the address's digest.
    InvitingAgainPrevented {
        project: ProjectLink,
        by: AddressDigest,
    },
    Snapshotted {
        issued: Issuing,
        issued_at: OffsetDateTime,
        joined: u32,
        withdrawn_at: Option<OffsetDateTime>,
        deleted_at: Option<OffsetDateTime>,
    },
}

/// An invitation for guests: people outside a subject's project follow its link to join, then read the subject
/// and comment on it; it says what it is for, may let only so many join and ask a password, until it is withdrawn.
/// Personal data: the address it is meant for, if any, and the account that issued it.
/// It also keeps what it is for, in the issuer's words, and the digest of its password.
/// Kept so that guests can join through its link.
/// Cleaned up: `delete-ended-guest-invitations` deletes it 30 days after it ended.
/// It ends when it is withdrawn, or when its reading copy closes.
/// `guests-withdraw-links-of-members-gone` withdraws it once its issuer leaves the project.
/// `guests-remember-reading-copies` deletes it at once when its reading copy is deleted.
/// `forget-deleted-guest-invitations` forgets it whole 30 days after it was deleted.
/// `forget-inactive-guests` withdraws it once it was issued 90 days ago and no guest of it is left.
/// Inactive guests are forgotten before, so a guest left is an account or was active in those 90 days.
/// This ends an invitation on a copy that never closes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestInvitation {
    issued: Issuing,
    issued_at: OffsetDateTime,
    joined: u32,
    withdrawn_at: Option<OffsetDateTime>,
    deleted_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuestInvitationRefused {
    #[error("an invitation is issued once")]
    AlreadyIssued,
    #[error("an invitation is issued before it is withdrawn")]
    NotIssuedYet,
    #[error("an invitation withdrawn or deleted lets nobody join")]
    Ended,
    #[error("as many joined through the invitation as it lets in")]
    Full,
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

    /// How many joined through it.
    pub fn joined(&self) -> u32 {
        self.joined
    }

    /// Whether as many joined through it as it lets in.
    /// Whether as many joined as it lets in. One for anyone lets in no more than any link may.
    pub fn is_full(&self) -> bool {
        let most = u32::try_from(JOINING_BY_ONE_LINK.most()).unwrap_or(u32::MAX);

        self.joined >= self.issued.meant.at_most().unwrap_or(most)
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

    /// Whether the invitation still stands: neither withdrawn nor deleted.
    /// One that stands may still be full, or invite to a subject that closed.
    pub fn stands(&self) -> bool {
        self.withdrawn_at.is_none() && !self.is_deleted()
    }
}

impl Event for GuestInvitationEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Issued(_) => ISSUED,
            Self::GuestJoined(_) => GUEST_JOINED,
            Self::Withdrawn => WITHDRAWN,
            Self::Deleted => DELETED,
            Self::SharedAgain(_) => SHARED_AGAIN,
            Self::InvitingAgainPrevented { .. } => INVITING_AGAIN_PREVENTED,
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
                Ok(vec![GuestInvitationEvent::Issued(*issuing)])
            }
            GuestInvitationCommand::Admit(_)
            | GuestInvitationCommand::Withdraw
            | GuestInvitationCommand::Delete
            | GuestInvitationCommand::ShareAgain(_)
            | GuestInvitationCommand::PreventInvitingAgain(_) => {
                Err(GuestInvitationRefused::NotIssuedYet)
            }
        }
    }

    fn from_first(event: &GuestInvitationEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            GuestInvitationEvent::Issued(issued) => Some(Self {
                issued: issued.clone(),
                issued_at: metadata.occurred_at,
                joined: 0,
                withdrawn_at: None,
                deleted_at: None,
            }),
            GuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                joined,
                withdrawn_at,
                deleted_at,
            } => Some(Self {
                issued: issued.clone(),
                issued_at: *issued_at,
                joined: *joined,
                withdrawn_at: *withdrawn_at,
                deleted_at: *deleted_at,
            }),
            GuestInvitationEvent::GuestJoined(_)
            | GuestInvitationEvent::Withdrawn
            | GuestInvitationEvent::Deleted
            | GuestInvitationEvent::SharedAgain(_)
            | GuestInvitationEvent::InvitingAgainPrevented { .. } => None,
        }
    }

    fn decide(
        &self,
        command: GuestInvitationCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestInvitationEvent>, GuestInvitationRefused> {
        match command {
            GuestInvitationCommand::Issue(_) => Err(GuestInvitationRefused::AlreadyIssued),
            GuestInvitationCommand::Admit(guest) => {
                if !self.stands() {
                    return Err(GuestInvitationRefused::Ended);
                }
                if self.is_full() {
                    return Err(GuestInvitationRefused::Full);
                }

                Ok(vec![GuestInvitationEvent::GuestJoined(guest)])
            }
            GuestInvitationCommand::Withdraw => {
                if !self.stands() {
                    return Ok(Vec::new());
                }

                Ok(vec![GuestInvitationEvent::Withdrawn])
            }
            GuestInvitationCommand::Delete => {
                if self.is_deleted() {
                    return Ok(Vec::new());
                }

                Ok(vec![GuestInvitationEvent::Deleted])
            }
            GuestInvitationCommand::ShareAgain(shared_as) => {
                if !self.stands() {
                    return Err(GuestInvitationRefused::Ended);
                }
                if self.is_full() {
                    return Err(GuestInvitationRefused::Full);
                }

                Ok(vec![GuestInvitationEvent::SharedAgain(Issuing {
                    shared_as,
                    ..self.issued.clone()
                })])
            }
            GuestInvitationCommand::PreventInvitingAgain(digest) => {
                Ok(vec![GuestInvitationEvent::InvitingAgainPrevented {
                    project: self.issued.project.clone(),
                    by: digest,
                }])
            }
        }
    }

    fn apply(&mut self, event: &GuestInvitationEvent, metadata: &EventMetadata) {
        match event {
            GuestInvitationEvent::Issued(_) => {}
            GuestInvitationEvent::GuestJoined(_) => self.joined += 1,
            GuestInvitationEvent::Withdrawn => self.withdrawn_at = Some(metadata.occurred_at),
            GuestInvitationEvent::Deleted => self.deleted_at = Some(metadata.occurred_at),
            GuestInvitationEvent::SharedAgain(_)
            | GuestInvitationEvent::InvitingAgainPrevented { .. } => {}
            GuestInvitationEvent::Snapshotted {
                issued,
                issued_at,
                joined,
                withdrawn_at,
                deleted_at,
            } => {
                self.issued = issued.clone();
                self.issued_at = *issued_at;
                self.joined = *joined;
                self.withdrawn_at = *withdrawn_at;
                self.deleted_at = *deleted_at;
            }
        }
    }

    fn snapshot(&self) -> GuestInvitationEvent {
        GuestInvitationEvent::Snapshotted {
            issued: self.issued.clone(),
            issued_at: self.issued_at,
            joined: self.joined,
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

    fn a_copy_shared_as() -> SharedAs {
        SharedAs {
            name: "Draft".to_owned(),
            open_until: None,
        }
    }

    fn issuing() -> Issuing {
        Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            issuer_membership_version: Some(Version::of(1)),
            meant: Meant::ForAnyone {
                purpose: Purpose::new("For Lena").expect("a purpose is fine"),
                at_most: Some(1),
            },
            token: LinkToken::kept("token".to_owned()),
            forget_token: None,
            password: None,
            shared_as: a_copy_shared_as(),
            language: None,
            known: None,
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
            GuestInvitation::begin(GuestInvitationCommand::Issue(Box::new(issuing())), &ada()),
            Ok(vec![GuestInvitationEvent::Issued(issuing())])
        );
        // and: an invitation issued is not issued again
        assert_eq!(
            an_invitation().decide(GuestInvitationCommand::Issue(Box::new(issuing())), &ada()),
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
        assert!(!invitation.stands());
        assert_eq!(invitation.withdrawn_at(), Some(clock::at(2_000)));
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Withdraw, &ada()),
            Ok(vec![])
        );
    }

    #[test]
    fn an_invitation_is_shared_again_as_issued_telling_what_it_shares_now_until_it_ends() {
        // given: an invitation that lets someone in, and the copy it shares renamed since
        let mut invitation = an_invitation();
        let renamed = SharedAs {
            name: "Draft, revised".to_owned(),
            open_until: Some(clock::at(9_000)),
        };

        // when: it is shared again
        let shared = invitation.decide(GuestInvitationCommand::ShareAgain(renamed.clone()), &ada());

        // then: it is shared as issued, but for what it shares, told as it is now
        assert_eq!(
            shared,
            Ok(vec![GuestInvitationEvent::SharedAgain(Issuing {
                shared_as: renamed.clone(),
                ..issuing()
            })])
        );

        // when: it is withdrawn, and shared again
        invitation.apply(&GuestInvitationEvent::Withdrawn, &at(2_000));
        // then: it is refused, as it lets nobody in
        assert_eq!(
            invitation.decide(GuestInvitationCommand::ShareAgain(renamed), &ada()),
            Err(GuestInvitationRefused::Ended)
        );
    }

    #[test]
    fn guests_join_an_invitation_until_it_is_full_and_none_once_it_is_withdrawn() {
        // given: an invitation letting one join
        let mut invitation = an_invitation();
        let (priya, jonas) = (
            GuestId::generate(clock::at(1_100)),
            GuestId::generate(clock::at(1_200)),
        );

        // when: priya joins
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Admit(priya), &Agent::System),
            Ok(vec![GuestInvitationEvent::GuestJoined(priya)])
        );
        invitation.apply(&GuestInvitationEvent::GuestJoined(priya), &at(1_100));

        // then: one joined, and it is full, so jonas does not
        assert_eq!(invitation.joined(), 1);
        assert!(invitation.is_full());
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Admit(jonas), &Agent::System),
            Err(GuestInvitationRefused::Full)
        );

        // when: it is withdrawn
        invitation.apply(&GuestInvitationEvent::Withdrawn, &at(2_000));

        // then: nobody joins it any more
        assert_eq!(
            invitation.decide(GuestInvitationCommand::Admit(jonas), &Agent::System),
            Err(GuestInvitationRefused::Ended)
        );
    }

    #[test]
    fn an_invitation_meant_for_an_address_lets_one_join_and_is_named_by_it() {
        // given: an invitation meant for lena's address
        let lena = EmailAddress::new("lena@example.org").expect("an address is fine");
        let for_lena = Issuing {
            meant: Meant::ForAddress(lena),
            ..issuing()
        };
        let mut invitation =
            GuestInvitation::from_first(&GuestInvitationEvent::Issued(for_lena), &at(1_000))
                .expect("an issued invitation is one");

        // expect: it is named by her address and lets one join
        assert_eq!(invitation.issued().meant.named(), "lena@example.org");
        assert_eq!(invitation.issued().meant.at_most(), Some(1));

        // when: someone joins through it
        let lena = GuestId::generate(clock::at(1_100));
        invitation.apply(&GuestInvitationEvent::GuestJoined(lena), &at(1_100));

        // then: it is full, and nobody else joins
        assert!(invitation.is_full());
        assert_eq!(
            invitation.decide(
                GuestInvitationCommand::Admit(GuestId::generate(clock::at(1_200))),
                &Agent::System
            ),
            Err(GuestInvitationRefused::Full)
        );
    }

    #[test]
    fn an_invitation_for_anyone_is_named_by_its_purpose_and_may_let_anyone_join() {
        // given: an invitation for the writing group, without a limit
        let group = Meant::ForAnyone {
            purpose: Purpose::new("Writing group").expect("a purpose is fine"),
            at_most: None,
        };

        // expect: it is named by its purpose and lets anyone join
        assert_eq!(group.named(), "Writing group");
        assert_eq!(group.at_most(), None);
    }

    #[test]
    fn an_invitation_for_anyone_lets_in_no_more_than_any_link_may() {
        // given: an invitation for anyone, without a limit
        let for_anyone = Issuing {
            meant: Meant::ForAnyone {
                purpose: Purpose::new("Writing group").expect("a purpose is fine"),
                at_most: None,
            },
            ..issuing()
        };
        let mut invitation =
            GuestInvitation::from_first(&GuestInvitationEvent::Issued(for_anyone), &at(1_000))
                .expect("an issued invitation is one");

        // when: as many join as any link may let in
        for each in 0..JOINING_BY_ONE_LINK.most() as i64 {
            invitation.apply(
                &GuestInvitationEvent::GuestJoined(GuestId::generate(clock::at(1_100 + each))),
                &at(1_100),
            );
        }

        // then: it is full, and nobody else joins
        assert!(invitation.is_full());
        assert_eq!(
            invitation.decide(
                GuestInvitationCommand::Admit(GuestId::generate(clock::at(9_000))),
                &Agent::System
            ),
            Err(GuestInvitationRefused::Full)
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
        assert!(!invitation.stands());
        for command in [
            GuestInvitationCommand::Delete,
            GuestInvitationCommand::Withdraw,
        ] {
            assert_eq!(invitation.decide(command, &Agent::System), Ok(vec![]));
        }
    }

    #[test]
    fn an_invitation_tells_inviting_again_prevented_even_once_deleted_and_stands_as_it_did() {
        // given: an invitation deleted
        let mut invitation = an_invitation();
        invitation.apply(&GuestInvitationEvent::Deleted, &at(2_000));
        let digest = AddressDigest::kept("digest_lena".to_owned());

        // when: inviting its address again is prevented
        let decided = invitation.decide(
            GuestInvitationCommand::PreventInvitingAgain(digest.clone()),
            &Agent::System,
        );

        // then: it tells so of its project, by the digest alone
        let prevented = GuestInvitationEvent::InvitingAgainPrevented {
            project: issuing().project,
            by: digest,
        };
        assert_eq!(decided, Ok(vec![prevented.clone()]));
        // and: it stands as it did
        let before = invitation.clone();
        invitation.apply(&prevented, &at(2_500));
        assert_eq!(invitation, before);
    }

    #[test]
    fn an_invitation_is_rebuilt_from_its_snapshot_as_it_was() {
        // given: an invitation one joined, withdrawn, then deleted
        let mut invitation = an_invitation();
        invitation.apply(
            &GuestInvitationEvent::GuestJoined(GuestId::generate(clock::at(1_500))),
            &at(1_500),
        );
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
