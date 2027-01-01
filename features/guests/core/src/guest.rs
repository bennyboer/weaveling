use std::collections::BTreeMap;

use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use speech::Language;
use thiserror::Error;
use time::{Duration, OffsetDateTime};

use crate::guest_name::GuestName;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::{Meant, Purpose};
use crate::secrets::{AccessTokenDigest, OneTimeTokenDigest};
use crate::subject::{ProjectLink, Subject};

pub const GUEST_KIND: AggregateType = AggregateType::of("guest");

const JOINED: EventName = EventName::of("JOINED");
const ACCESS_TOKEN_RENEWED: EventName = EventName::of("ACCESS_TOKEN_RENEWED");
const RENAMED: EventName = EventName::of("RENAMED");
const SHUT_OUT: EventName = EventName::of("SHUT_OUT");
const LET_BACK_IN: EventName = EventName::of("LET_BACK_IN");
const SHUT_OUT_SETTLED: EventName = EventName::of("SHUT_OUT_SETTLED");
const FORGOTTEN: EventName = EventName::of("FORGOTTEN");
const ONE_TIME_TOKEN_ISSUED: EventName = EventName::of("ONE_TIME_TOKEN_ISSUED");
const ONE_TIME_TOKEN_USED: EventName = EventName::of("ONE_TIME_TOKEN_USED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

/// How long a one-time token signs a guest in after it was issued, unless it was used.
pub const ONE_TIME_TOKEN_VALID_FOR: Duration = Duration::days(7);

impl From<&GuestId> for AggregateId {
    fn from(id: &GuestId) -> Self {
        AggregateId::from(id.to_string())
    }
}

/// A guest joining through an invitation: to what, in which project, through which invitation and what told it
/// apart, and who joined. That is kept, so it still tells how they came once the invitation is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joining {
    pub invitation: GuestInvitationId,
    pub subject: Subject,
    pub project: ProjectLink,
    pub through: Through,
    pub who: Joiner,
    /// The language the guest's mails go out in; only for a guest without an account who left an address.
    pub language: Option<Language>,
}

/// What told apart the invitation a guest came through: what it was for, where it was passed on by hand,
/// the address it was made for, or that it was made for the account that joined, told by a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Through {
    Purpose(Purpose),
    Address(EmailAddress),
    Account,
}

impl Through {
    /// What told apart the invitation meant so.
    pub fn of(meant: &Meant) -> Self {
        match meant {
            Meant::ForAnyone { purpose, .. } => Self::Purpose(purpose.clone()),
            Meant::ForAddress(email) => Self::Address(email.clone()),
            Meant::ForAccount(_) => Self::Account,
        }
    }

    /// The purpose, or the address, as it is shown; nothing for an account, named as whoever joined.
    pub fn named(&self) -> &str {
        match self {
            Self::Purpose(purpose) => purpose.as_str(),
            Self::Address(email) => email.as_str(),
            Self::Account => "",
        }
    }
}

/// Who joined: an account outside the project, as itself, or someone without an account, under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Joiner {
    /// An account, which goes by the name it signed up with and needs no link of its own.
    Account(AccountId),
    /// Someone without an account: the name they go by, the address they left, if any,
    /// and the digest of the access token their own link ends with.
    Named {
        name: GuestName,
        email: Option<EmailAddress>,
        access_token: AccessTokenDigest,
    },
}

impl Joiner {
    /// The account that joined as itself.
    pub fn account(&self) -> Option<&AccountId> {
        match self {
            Self::Account(account) => Some(account),
            Self::Named { .. } => None,
        }
    }

    /// The name a guest without an account goes by; an account's is its own.
    pub fn name(&self) -> Option<&GuestName> {
        match self {
            Self::Named { name, .. } => Some(name),
            Self::Account(_) => None,
        }
    }

    /// The address a guest without an account left, if any.
    pub fn email(&self) -> Option<&EmailAddress> {
        match self {
            Self::Named { email, .. } => email.as_ref(),
            Self::Account(_) => None,
        }
    }

    /// The digest of the access token that lets a guest without an account in now:
    /// the one they joined with, or the last renewed.
    pub fn access_token(&self) -> Option<&AccessTokenDigest> {
        match self {
            Self::Named { access_token, .. } => Some(access_token),
            Self::Account(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestCommand {
    Join(Joining),
    /// Gives the guest a new access token, as their own link is sent again; the one before lets nobody in any more.
    RenewAccessToken(AccessTokenDigest),
    /// The guest goes by another name from now on; the name they already go by changes nothing.
    Rename(GuestName),
    /// The guest may no longer read what they joined, nor comment on it; one shut out already changes nothing.
    ShutOut,
    /// A guest shut out may read and comment again; one let in already changes nothing.
    LetBackIn,
    /// The shut-out stood long enough not to be undone as a mistake; a guest let in, or settled already,
    /// changes nothing.
    SettleShutOut,
    /// The guest is forgotten whole, as the invitation they joined through is, whatever became of them.
    /// Where they asked for it themselves, they may ask for their comments to be deleted too.
    Forget {
        delete_comments: bool,
    },
    /// Issues a one-time token for a mail to sign the guest in with; where the mail leads, its link tells.
    /// An account signs in as itself and is issued none.
    IssueOneTimeToken(OneTimeTokenDigest),
    /// Uses up a one-time token; one not issued, or used already, is refused.
    UseOneTimeToken(OneTimeTokenDigest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuestEvent {
    Joined(Joining),
    AccessTokenRenewed(AccessTokenDigest),
    Renamed(GuestName),
    ShutOut,
    LetBackIn,
    /// The guest's shut-out settled: they stayed shut out for `SHUT_OUT_SETTLES_AFTER`, seven days, without being let
    /// back in, so it is no longer taken for a mistake that may be undone as if it never happened.
    /// Whatever was kept in case it was undone may be let go now. The guest may still be let back in later,
    /// and a shut-out after that settles of its own.
    ShutOutSettled,
    /// The guest is forgotten whole, with the invitation they joined through: whoever keeps anything of them lets it go,
    /// and nothing told of them later brings them back. Their events go with this one, so it is the last.
    /// Where they asked for their comments to be deleted, it says so, for the comments to take their words away.
    Forgotten {
        delete_comments: bool,
    },
    OneTimeTokenIssued(OneTimeTokenDigest),
    OneTimeTokenUsed(OneTimeTokenDigest),
    Snapshotted {
        joined: Joining,
        joined_at: OffsetDateTime,
        shut_out_at: Option<OffsetDateTime>,
        shut_out_settled: bool,
        one_time_tokens: BTreeMap<OneTimeTokenDigest, OffsetDateTime>,
    },
}

/// Someone who joined through an invitation, to read its subject and comment on it: an account outside the project,
/// or someone without one, under their name.
/// Personal data: the name and address of a guest without an account.
/// For an account, only its id.
/// It also keeps the digests of their access token and one-time tokens.
/// Kept so that the guest can come back and act as themselves.
/// Cleaned up: forgotten whole with the invitation they joined through.
/// `forget-deleted-guest-invitations` does this 30 days after the invitation was deleted.
/// `guests-remember-account-names` forgets a guest who joined as an account once the account is deleted.
/// `forget-inactive-guests` forgets a guest without an account 90 days after their last request.
/// They are not told, as they can simply be invited again.
/// A guest who joined as an account is not forgotten for being inactive.
/// Their requests are made as the account and never reach this feature, so it cannot tell when they were last active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guest {
    joined: Joining,
    joined_at: OffsetDateTime,
    shut_out_at: Option<OffsetDateTime>,
    shut_out_settled: bool,
    /// The one-time tokens issued and not used yet, with when each was issued.
    one_time_tokens: BTreeMap<OneTimeTokenDigest, OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GuestRefused {
    #[error("a guest joins once")]
    AlreadyJoined,
    #[error("a guest joins before anything else is done as them")]
    NotJoinedYet,
    #[error("an account goes by its own name and needs no link of its own")]
    JoinedAsAccount,
    #[error("a one-time token is used once, and only as it was issued")]
    OneTimeTokenNotThere,
}

impl Guest {
    pub fn joined(&self) -> &Joining {
        &self.joined
    }

    pub fn joined_at(&self) -> OffsetDateTime {
        self.joined_at
    }

    /// When the guest was shut out; none while they are let in.
    pub fn shut_out_at(&self) -> Option<OffsetDateTime> {
        self.shut_out_at
    }

    pub fn is_shut_out(&self) -> bool {
        self.shut_out_at.is_some()
    }

    /// Whether the guest's shut-out stood long enough not to be undone as a mistake; none while they are let in.
    pub fn is_shut_out_settled(&self) -> bool {
        self.shut_out_settled
    }

    /// Whether the one-time token with that digest was issued, is not used, and still signs the guest in at that time.
    pub fn one_time_token_valid_at(&self, digest: &OneTimeTokenDigest, at: OffsetDateTime) -> bool {
        self.one_time_tokens
            .get(digest)
            .is_some_and(|issued_at| still_valid(*issued_at, at))
    }
}

/// Whether a one-time token issued then still signs the guest in at that time.
fn still_valid(issued_at: OffsetDateTime, at: OffsetDateTime) -> bool {
    at < issued_at + ONE_TIME_TOKEN_VALID_FOR
}

impl Event for GuestEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Joined(_) => JOINED,
            Self::AccessTokenRenewed(_) => ACCESS_TOKEN_RENEWED,
            Self::Renamed(_) => RENAMED,
            Self::ShutOut => SHUT_OUT,
            Self::LetBackIn => LET_BACK_IN,
            Self::ShutOutSettled => SHUT_OUT_SETTLED,
            Self::Forgotten { .. } => FORGOTTEN,
            Self::OneTimeTokenIssued(_) => ONE_TIME_TOKEN_ISSUED,
            Self::OneTimeTokenUsed(_) => ONE_TIME_TOKEN_USED,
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

impl Aggregate for Guest {
    type Command = GuestCommand;
    type Event = GuestEvent;
    type Error = GuestRefused;

    const KIND: AggregateType = GUEST_KIND;

    fn begin(command: GuestCommand, _agent: &Agent) -> Result<Vec<GuestEvent>, GuestRefused> {
        match command {
            GuestCommand::Join(joining) => Ok(vec![GuestEvent::Joined(joining)]),
            GuestCommand::RenewAccessToken(_)
            | GuestCommand::Rename(_)
            | GuestCommand::ShutOut
            | GuestCommand::LetBackIn
            | GuestCommand::SettleShutOut
            | GuestCommand::Forget { .. }
            | GuestCommand::IssueOneTimeToken(_)
            | GuestCommand::UseOneTimeToken(_) => Err(GuestRefused::NotJoinedYet),
        }
    }

    fn from_first(event: &GuestEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            GuestEvent::Joined(joined) => Some(Self {
                joined: joined.clone(),
                joined_at: metadata.occurred_at,
                shut_out_at: None,
                shut_out_settled: false,
                one_time_tokens: BTreeMap::new(),
            }),
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
                shut_out_settled,
                one_time_tokens,
            } => Some(Self {
                joined: joined.clone(),
                joined_at: *joined_at,
                shut_out_at: *shut_out_at,
                shut_out_settled: *shut_out_settled,
                one_time_tokens: one_time_tokens.clone(),
            }),
            GuestEvent::AccessTokenRenewed(_)
            | GuestEvent::Renamed(_)
            | GuestEvent::ShutOut
            | GuestEvent::LetBackIn
            | GuestEvent::ShutOutSettled
            | GuestEvent::Forgotten { .. }
            | GuestEvent::OneTimeTokenIssued(_)
            | GuestEvent::OneTimeTokenUsed(_) => None,
        }
    }

    fn decide(
        &self,
        command: GuestCommand,
        _agent: &Agent,
    ) -> Result<Vec<GuestEvent>, GuestRefused> {
        match (command, &self.joined.who) {
            (GuestCommand::Join(_), _) => Err(GuestRefused::AlreadyJoined),
            (GuestCommand::Forget { delete_comments }, _) => {
                Ok(vec![GuestEvent::Forgotten { delete_comments }])
            }
            (GuestCommand::ShutOut, _) => {
                if self.is_shut_out() {
                    return Ok(vec![]);
                }

                Ok(vec![GuestEvent::ShutOut])
            }
            (GuestCommand::LetBackIn, _) => {
                if !self.is_shut_out() {
                    return Ok(vec![]);
                }

                Ok(vec![GuestEvent::LetBackIn])
            }
            (GuestCommand::SettleShutOut, _) => {
                if !self.is_shut_out() || self.shut_out_settled {
                    return Ok(vec![]);
                }

                Ok(vec![GuestEvent::ShutOutSettled])
            }
            (GuestCommand::UseOneTimeToken(digest), _) => {
                if !self.one_time_tokens.contains_key(&digest) {
                    return Err(GuestRefused::OneTimeTokenNotThere);
                }

                Ok(vec![GuestEvent::OneTimeTokenUsed(digest)])
            }
            (
                GuestCommand::RenewAccessToken(_)
                | GuestCommand::Rename(_)
                | GuestCommand::IssueOneTimeToken(_),
                Joiner::Account(_),
            ) => Err(GuestRefused::JoinedAsAccount),
            (GuestCommand::IssueOneTimeToken(digest), Joiner::Named { .. }) => {
                Ok(vec![GuestEvent::OneTimeTokenIssued(digest)])
            }
            (GuestCommand::RenewAccessToken(access_token), Joiner::Named { .. }) => {
                Ok(vec![GuestEvent::AccessTokenRenewed(access_token)])
            }
            (GuestCommand::Rename(name), Joiner::Named { name: going_by, .. }) => {
                if &name == going_by {
                    return Ok(vec![]);
                }

                Ok(vec![GuestEvent::Renamed(name)])
            }
        }
    }

    fn apply(&mut self, event: &GuestEvent, metadata: &EventMetadata) {
        match event {
            GuestEvent::Joined(_) | GuestEvent::Forgotten { .. } => {}
            GuestEvent::ShutOut => {
                self.shut_out_at = Some(metadata.occurred_at);
                self.shut_out_settled = false;
            }
            GuestEvent::LetBackIn => {
                self.shut_out_at = None;
                self.shut_out_settled = false;
            }
            GuestEvent::ShutOutSettled => self.shut_out_settled = true,
            GuestEvent::OneTimeTokenIssued(digest) => {
                let issued_at = metadata.occurred_at;
                self.one_time_tokens
                    .retain(|_, earlier| still_valid(*earlier, issued_at));
                self.one_time_tokens.insert(digest.clone(), issued_at);
            }
            GuestEvent::OneTimeTokenUsed(digest) => {
                self.one_time_tokens.remove(digest);
            }
            GuestEvent::AccessTokenRenewed(renewed) => {
                if let Joiner::Named { access_token, .. } = &mut self.joined.who {
                    *access_token = renewed.clone();
                }
            }
            GuestEvent::Renamed(renamed) => {
                if let Joiner::Named { name, .. } = &mut self.joined.who {
                    *name = renamed.clone();
                }
            }
            GuestEvent::Snapshotted {
                joined,
                joined_at,
                shut_out_at,
                shut_out_settled,
                one_time_tokens,
            } => {
                self.joined = joined.clone();
                self.joined_at = *joined_at;
                self.shut_out_at = *shut_out_at;
                self.shut_out_settled = *shut_out_settled;
                self.one_time_tokens = one_time_tokens.clone();
            }
        }
    }

    fn snapshot(&self) -> GuestEvent {
        GuestEvent::Snapshotted {
            joined: self.joined.clone(),
            joined_at: self.joined_at,
            shut_out_at: self.shut_out_at,
            shut_out_settled: self.shut_out_settled,
            one_time_tokens: self.one_time_tokens.clone(),
        }
    }

    /// The project, and, so that whoever hears any of the guest's events knows whom it is about,
    /// the subject they joined and the account they joined as, where they did.
    fn context(&self) -> AggregateContext {
        let told = AggregateContext::default()
            .with(context::PROJECT, self.joined.project.to_string())
            .with(context::SUBJECT, self.joined.subject.written());

        match self.joined.who.account() {
            Some(account) => told.with(context::ACCOUNT, account.to_string()),
            None => told,
        }
    }
}
