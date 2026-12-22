use std::collections::BTreeSet;

use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use ids::Uuid;
use thiserror::Error;
use time::OffsetDateTime;

use crate::guest_name::GuestName;
use crate::id::{GuestId, KnownProjectGuestId};
use crate::subject::{ProjectLink, Subject};

pub const KNOWN_PROJECT_GUEST_KIND: AggregateType = AggregateType::of("known-project-guest");

const JOINED: EventName = EventName::of("JOINED");
const CONSENT_GIVEN: EventName = EventName::of("CONSENT_GIVEN");
const CONSENT_WITHDRAWN: EventName = EventName::of("CONSENT_WITHDRAWN");
const CONTACTED: EventName = EventName::of("CONTACTED");
const RENAMED: EventName = EventName::of("RENAMED");
const LEFT: EventName = EventName::of("LEFT");
const FORGOTTEN: EventName = EventName::of("FORGOTTEN");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

/// What the ids of known project guests are drawn from, together with the project and who they are.
const KNOWN_IN_PROJECTS: Uuid = Uuid::from_u128(0x2d8e_5a41_7c03_4b9f_a6e1_3f70_b85c_d214);

impl From<&KnownProjectGuestId> for AggregateId {
    fn from(id: &KnownProjectGuestId) -> Self {
        AggregateId::from(id.to_string())
    }
}

/// Whom a project knows as its guest: someone without an account by the address they left,
/// or an account outside the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnownAs {
    Address(EmailAddress),
    Account(AccountId),
}

impl KnownProjectGuestId {
    /// The known guest someone is in a project: the same whichever of its copies they join,
    /// so joining finds them without asking a list.
    pub fn of(project: &ProjectLink, who: &KnownAs) -> Self {
        let who = match who {
            KnownAs::Address(email) => format!("address:{}", email.as_str()),
            KnownAs::Account(account) => format!("account:{account}"),
        };

        Self::from(Uuid::new_v5(
            &KNOWN_IN_PROJECTS,
            format!("{project} {who}").as_bytes(),
        ))
    }
}

/// What a known project guest may agree to, for the whole project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Consent {
    /// Being told by mail when someone mentions them.
    MentionsByMail,
    /// Being invited again by the project's owners and authors.
    InviteAgain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnownProjectGuestCommand {
    /// A guest joined one of the project's copies as them, consenting to what they ticked;
    /// joining adds consents and never withdraws one.
    /// The name is the one they gave, none for an account.
    /// The invited address is the one the link was made for, if it was made for one.
    Join {
        project: ProjectLink,
        who: KnownAs,
        guest: GuestId,
        name: Option<GuestName>,
        subject: Subject,
        invited_address: Option<EmailAddress>,
        consents: BTreeSet<Consent>,
    },
    /// A guest they joined as goes by another name; an account's name is not theirs to keep.
    Rename(GuestName),
    /// They consent from now on; a consent given already changes nothing.
    Give(Consent),
    /// They consent no more; a consent not given changes nothing.
    Withdraw(Consent),
    /// The owners or authors reached out to them again, by inviting their address.
    Contact,
    /// A guest they joined as is forgotten.
    /// Once the last is, they are forgotten too, unless they can still be reached.
    Leave(GuestId),
    /// The project's owners or authors forget them, while their guests keep reading.
    Forget,
    /// They are forgotten if no guest of theirs is left and they were last contacted before the time.
    ForgetIfUncontactedSince(OffsetDateTime),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KnownProjectGuestEvent {
    /// A guest joined one of the project's copies as them; the first makes them known.
    Joined {
        project: ProjectLink,
        who: KnownAs,
        guest: GuestId,
        name: Option<GuestName>,
        subject: Subject,
        invited_address: Option<EmailAddress>,
    },
    ConsentGiven(Consent),
    ConsentWithdrawn(Consent),
    Contacted,
    Renamed(GuestName),
    Left(GuestId),
    /// They are forgotten whole, as the last guest they joined as is: whoever keeps anything of them lets it go.
    /// Their events go with this one, so it is the last.
    Forgotten,
    Snapshotted {
        project: ProjectLink,
        who: KnownAs,
        guests: BTreeSet<GuestId>,
        name: Option<GuestName>,
        subjects: Vec<Subject>,
        invited_address: Option<EmailAddress>,
        consents: BTreeSet<Consent>,
        last_contacted_at: OffsetDateTime,
        known_since: OffsetDateTime,
    },
}

/// Someone a project knows as its guest, by address or by account, whichever of its copies they joined:
/// the guests they joined as, what they consent to, and when they were last contacted.
/// They also keep what the owners and authors find of them once their guests are gone:
/// the name they last gave, the copies they joined, and the address the owners last invited.
/// Personal data: the address a guest left, or an account's id, the name they gave, the address invited,
/// and what they consent to.
/// Kept so that a project knows the same guest on all its reading copies,
/// and its owners and authors find whom they may invite again.
/// Cleaned up: forgotten whole when the last guest they joined as is forgotten, unless they can still be reached.
/// `forget-deleted-guest-invitations` forgets that guest with their invitation.
/// One still reachable without a guest is forgotten by `forget-uncontacted-known-guests`,
/// 90 days after they were last contacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownProjectGuest {
    project: ProjectLink,
    who: KnownAs,
    guests: BTreeSet<GuestId>,
    name: Option<GuestName>,
    subjects: Vec<Subject>,
    invited_address: Option<EmailAddress>,
    consents: BTreeSet<Consent>,
    last_contacted_at: OffsetDateTime,
    known_since: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KnownProjectGuestRefused {
    #[error("a project knows someone as its guest once they joined one of its copies")]
    NotKnownYet,
}

impl KnownProjectGuest {
    pub fn project(&self) -> &ProjectLink {
        &self.project
    }

    pub fn who(&self) -> &KnownAs {
        &self.who
    }

    /// The guests they joined as, and are not forgotten.
    pub fn guests(&self) -> &BTreeSet<GuestId> {
        &self.guests
    }

    /// The name they last gave; none for an account, which goes by its own.
    pub fn name(&self) -> Option<&GuestName> {
        self.name.as_ref()
    }

    /// The copies they joined, the first joined first.
    pub fn subjects(&self) -> &[Subject] {
        &self.subjects
    }

    /// The address the owners or authors last made a link for that they joined through.
    pub fn invited_address(&self) -> Option<&EmailAddress> {
        self.invited_address.as_ref()
    }

    pub fn consents_to(&self, consent: Consent) -> bool {
        self.consents.contains(&consent)
    }

    pub fn consents(&self) -> &BTreeSet<Consent> {
        &self.consents
    }

    /// When they last joined one of the project's copies, or their address was last invited.
    pub fn last_contacted_at(&self) -> OffsetDateTime {
        self.last_contacted_at
    }

    /// Whether the owners and authors may reach them again: an account always, an address once allowed.
    pub fn is_reachable(&self) -> bool {
        match &self.who {
            KnownAs::Account(_) => true,
            KnownAs::Address(_) => self.consents_to(Consent::InviteAgain),
        }
    }

    /// The events a guest joining adds: the guest, unless they joined as them before,
    /// and whatever they consent to that they did not yet.
    fn joining(
        &self,
        guest: GuestId,
        name: Option<GuestName>,
        subject: Subject,
        invited_address: Option<EmailAddress>,
        consents: &BTreeSet<Consent>,
    ) -> Vec<KnownProjectGuestEvent> {
        let joined = (!self.guests.contains(&guest)).then(|| KnownProjectGuestEvent::Joined {
            project: self.project.clone(),
            who: self.who.clone(),
            guest,
            name,
            subject,
            invited_address,
        });

        joined
            .into_iter()
            .chain(
                consents
                    .difference(&self.consents)
                    .map(|consent| KnownProjectGuestEvent::ConsentGiven(*consent)),
            )
            .collect()
    }
}

impl Event for KnownProjectGuestEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Joined { .. } => JOINED,
            Self::ConsentGiven(_) => CONSENT_GIVEN,
            Self::ConsentWithdrawn(_) => CONSENT_WITHDRAWN,
            Self::Contacted => CONTACTED,
            Self::Renamed(_) => RENAMED,
            Self::Left(_) => LEFT,
            Self::Forgotten => FORGOTTEN,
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

impl Aggregate for KnownProjectGuest {
    type Command = KnownProjectGuestCommand;
    type Event = KnownProjectGuestEvent;
    type Error = KnownProjectGuestRefused;

    const KIND: AggregateType = KNOWN_PROJECT_GUEST_KIND;

    fn begin(
        command: KnownProjectGuestCommand,
        _agent: &Agent,
    ) -> Result<Vec<KnownProjectGuestEvent>, KnownProjectGuestRefused> {
        match command {
            KnownProjectGuestCommand::Join {
                project,
                who,
                guest,
                name,
                subject,
                invited_address,
                consents,
            } => {
                let unknown = Self {
                    project,
                    who,
                    guests: BTreeSet::new(),
                    name: None,
                    subjects: Vec::new(),
                    invited_address: None,
                    consents: BTreeSet::new(),
                    last_contacted_at: OffsetDateTime::UNIX_EPOCH,
                    known_since: OffsetDateTime::UNIX_EPOCH,
                };

                Ok(unknown.joining(guest, name, subject, invited_address, &consents))
            }
            KnownProjectGuestCommand::Rename(_)
            | KnownProjectGuestCommand::Give(_)
            | KnownProjectGuestCommand::Withdraw(_)
            | KnownProjectGuestCommand::Contact
            | KnownProjectGuestCommand::Leave(_)
            | KnownProjectGuestCommand::Forget
            | KnownProjectGuestCommand::ForgetIfUncontactedSince(_) => {
                Err(KnownProjectGuestRefused::NotKnownYet)
            }
        }
    }

    fn from_first(event: &KnownProjectGuestEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            KnownProjectGuestEvent::Joined {
                project,
                who,
                guest,
                name,
                subject,
                invited_address,
            } => Some(Self {
                project: project.clone(),
                who: who.clone(),
                guests: BTreeSet::from([*guest]),
                name: name.clone(),
                subjects: vec![subject.clone()],
                invited_address: invited_address.clone(),
                consents: BTreeSet::new(),
                last_contacted_at: metadata.occurred_at,
                known_since: metadata.occurred_at,
            }),
            KnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                name,
                subjects,
                invited_address,
                consents,
                last_contacted_at,
                known_since,
            } => Some(Self {
                project: project.clone(),
                who: who.clone(),
                guests: guests.clone(),
                name: name.clone(),
                subjects: subjects.clone(),
                invited_address: invited_address.clone(),
                consents: consents.clone(),
                last_contacted_at: *last_contacted_at,
                known_since: *known_since,
            }),
            KnownProjectGuestEvent::ConsentGiven(_)
            | KnownProjectGuestEvent::ConsentWithdrawn(_)
            | KnownProjectGuestEvent::Contacted
            | KnownProjectGuestEvent::Renamed(_)
            | KnownProjectGuestEvent::Left(_)
            | KnownProjectGuestEvent::Forgotten => None,
        }
    }

    fn decide(
        &self,
        command: KnownProjectGuestCommand,
        _agent: &Agent,
    ) -> Result<Vec<KnownProjectGuestEvent>, KnownProjectGuestRefused> {
        match command {
            KnownProjectGuestCommand::Join {
                guest,
                name,
                subject,
                invited_address,
                consents,
                ..
            } => Ok(self.joining(guest, name, subject, invited_address, &consents)),
            KnownProjectGuestCommand::Rename(name) => {
                if matches!(self.who, KnownAs::Account(_)) || self.name.as_ref() == Some(&name) {
                    return Ok(vec![]);
                }

                Ok(vec![KnownProjectGuestEvent::Renamed(name)])
            }
            KnownProjectGuestCommand::Give(consent) => {
                if self.consents_to(consent) {
                    return Ok(vec![]);
                }

                Ok(vec![KnownProjectGuestEvent::ConsentGiven(consent)])
            }
            KnownProjectGuestCommand::Withdraw(consent) => {
                if !self.consents_to(consent) {
                    return Ok(vec![]);
                }

                Ok(vec![KnownProjectGuestEvent::ConsentWithdrawn(consent)])
            }
            KnownProjectGuestCommand::Contact => Ok(vec![KnownProjectGuestEvent::Contacted]),
            KnownProjectGuestCommand::Leave(guest) => {
                if !self.guests.contains(&guest) {
                    return Ok(vec![]);
                }
                if self.guests.len() == 1 && !self.is_reachable() {
                    return Ok(vec![
                        KnownProjectGuestEvent::Left(guest),
                        KnownProjectGuestEvent::Forgotten,
                    ]);
                }

                Ok(vec![KnownProjectGuestEvent::Left(guest)])
            }
            KnownProjectGuestCommand::Forget => Ok(vec![KnownProjectGuestEvent::Forgotten]),
            KnownProjectGuestCommand::ForgetIfUncontactedSince(since) => {
                if !self.guests.is_empty() || self.last_contacted_at >= since {
                    return Ok(vec![]);
                }

                Ok(vec![KnownProjectGuestEvent::Forgotten])
            }
        }
    }

    fn apply(&mut self, event: &KnownProjectGuestEvent, metadata: &EventMetadata) {
        match event {
            KnownProjectGuestEvent::Forgotten => {}
            KnownProjectGuestEvent::Joined {
                guest,
                name,
                subject,
                invited_address,
                ..
            } => {
                self.guests.insert(*guest);
                if name.is_some() {
                    self.name = name.clone();
                }
                if !self.subjects.contains(subject) {
                    self.subjects.push(subject.clone());
                }
                if invited_address.is_some() {
                    self.invited_address = invited_address.clone();
                }
                self.last_contacted_at = metadata.occurred_at;
            }
            KnownProjectGuestEvent::Renamed(name) => {
                self.name = Some(name.clone());
            }
            KnownProjectGuestEvent::Contacted => {
                self.last_contacted_at = metadata.occurred_at;
            }
            KnownProjectGuestEvent::Left(guest) => {
                self.guests.remove(guest);
            }
            KnownProjectGuestEvent::ConsentGiven(consent) => {
                self.consents.insert(*consent);
            }
            KnownProjectGuestEvent::ConsentWithdrawn(consent) => {
                self.consents.remove(consent);
            }
            KnownProjectGuestEvent::Snapshotted {
                project,
                who,
                guests,
                name,
                subjects,
                invited_address,
                consents,
                last_contacted_at,
                known_since,
            } => {
                self.project = project.clone();
                self.who = who.clone();
                self.guests = guests.clone();
                self.name = name.clone();
                self.subjects = subjects.clone();
                self.invited_address = invited_address.clone();
                self.consents = consents.clone();
                self.last_contacted_at = *last_contacted_at;
                self.known_since = *known_since;
            }
        }
    }

    fn snapshot(&self) -> KnownProjectGuestEvent {
        KnownProjectGuestEvent::Snapshotted {
            project: self.project.clone(),
            who: self.who.clone(),
            guests: self.guests.clone(),
            name: self.name.clone(),
            subjects: self.subjects.clone(),
            invited_address: self.invited_address.clone(),
            consents: self.consents.clone(),
            last_contacted_at: self.last_contacted_at,
            known_since: self.known_since,
        }
    }

    /// The project, since when they are known, and the account they are known as, where they are,
    /// never the address.
    fn context(&self) -> AggregateContext {
        let told = AggregateContext::default()
            .with(context::PROJECT, self.project.to_string())
            .with(
                context::KNOWN_SINCE,
                clock::text::serialize(self.known_since),
            );

        match &self.who {
            KnownAs::Account(account) => told.with(context::ACCOUNT, account.to_string()),
            KnownAs::Address(_) => told,
        }
    }
}
