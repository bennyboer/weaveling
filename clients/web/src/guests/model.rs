use guests_contract::{
    GuestInvitationDTO, InSubjectDTO, InvitedToDTO, JoinedDTO, JoinedGuestDTO, JoinedSubjectDTO,
    KnownGuestDTO, MeantDTO, SubjectDTO, ThroughDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::networking::http::ApiError;

crate::shared::ids::id! {
    /// Names an invitation to a reading copy, a link.
    GuestInvitationId
}

crate::shared::ids::id! {
    /// Names someone who joined a reading copy as a guest.
    GuestId
}

crate::shared::ids::id! {
    /// Names a known guest, whom owners and authors may invite again.
    KnownGuestId
}

/// An invitation to a reading copy, as owners and authors find it listed; the UI calls it a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestInvitation {
    pub id: GuestInvitationId,
    pub meant: Meant,
    /// What the link's address ends with; none once it is withdrawn, as it leads nowhere any more.
    pub token: Option<String>,
    pub joined: u32,
    pub asks_password: bool,
    pub issued_at: OffsetDateTime,
    pub withdrawn_at: Option<OffsetDateTime>,
}

/// Whom an invitation is meant for: whoever its link is passed on to by hand, told apart by what it is for
/// and perhaps letting only so many join; the one person at an address it is mailed to, marked where they are
/// a known guest; a known guest at an address they gave themselves, shown by the name they joined with;
/// or an account, told by a notice, shown by its name. A name is none once its account is deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meant {
    Anyone {
        purpose: String,
        at_most: Option<u32>,
    },
    Address {
        email: String,
        known: bool,
    },
    KnownGuest {
        name: Option<String>,
    },
    Account {
        name: Option<String>,
    },
}

impl Meant {
    /// How many may join through it at most: one for a person, none for anyone without a limit.
    pub fn at_most(&self) -> Option<u32> {
        match self {
            Self::Anyone { at_most, .. } => *at_most,
            Self::Address { .. } | Self::KnownGuest { .. } | Self::Account { .. } => Some(1),
        }
    }

    /// What tells it apart among the others: what it is for, the address it was made for,
    /// or the name of whom it was made for; none once that account is deleted.
    pub fn named(&self) -> Option<&str> {
        match self {
            Self::Anyone { purpose, .. } => Some(purpose),
            Self::Address { email, .. } => Some(email),
            Self::KnownGuest { name } | Self::Account { name } => name.as_deref(),
        }
    }

    /// Whether it was made for a known guest.
    pub fn is_for_a_known_guest(&self) -> bool {
        matches!(
            self,
            Self::Address { known: true, .. } | Self::KnownGuest { .. }
        )
    }

    /// Whether it is told by a notice rather than mailed, as it was made for an account.
    pub fn is_told_by_a_notice(&self) -> bool {
        matches!(self, Self::Account { .. })
    }
}

impl GuestInvitation {
    /// Whether the invitation still stands: not withdrawn.
    pub fn stands(&self) -> bool {
        self.withdrawn_at.is_none()
    }

    /// Whether as many joined as it was made for.
    pub fn is_full(&self) -> bool {
        self.meant
            .at_most()
            .is_some_and(|at_most| self.joined >= at_most)
    }

    /// Whether it was mailed to one address, and nobody joined through it yet.
    pub fn awaits_its_person(&self) -> bool {
        matches!(self.meant, Meant::Address { .. } | Meant::KnownGuest { .. }) && self.joined == 0
    }
}

/// A link as the server lists it; a moment it cannot read is unexpected.
pub fn to_guest_invitation(dto: GuestInvitationDTO) -> Result<GuestInvitation, ApiError> {
    Ok(GuestInvitation {
        id: GuestInvitationId::from(dto.id),
        meant: match dto.meant {
            MeantDTO::Anyone { purpose, at_most } => Meant::Anyone { purpose, at_most },
            MeantDTO::Address { email, known } => Meant::Address { email, known },
            MeantDTO::KnownGuest { name } => Meant::KnownGuest { name },
            MeantDTO::Account { name } => Meant::Account { name },
        },
        token: dto.token,
        joined: dto.joined,
        asks_password: dto.asks_password,
        issued_at: moment(&dto.issued_at)?,
        withdrawn_at: dto.withdrawn_at.as_deref().map(moment).transpose()?,
    })
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

/// What a link leads to, as whoever follows it is told before joining.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvitedTo {
    /// Whoever follows it is a member of the project, and reads the subject there.
    AlreadyMember {
        project: ProjectId,
        subject: Subject,
    },
    Open {
        shared_by: Option<String>,
        subject_name: String,
        open_until: Option<OffsetDateTime>,
        asks_password: bool,
        /// The address the link was made for; none for a link passed on by hand.
        email: Option<String>,
        /// Whether it was made for an account, which alone may join through it, as itself.
        for_account: bool,
    },
    Full,
    Closed,
}

/// What a link lets whoever joins read and comment on: for now a reading copy, by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    ReadingCopy(ReadingCopyId),
}

impl Subject {
    /// The kind of subject, as an address names it.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ReadingCopy(_) => "reading-copy",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::ReadingCopy(id) => id.as_str(),
        }
    }

    /// The subject an address names by its kind and its id; none for a kind not known.
    pub fn addressed(kind: &str, id: String) -> Option<Self> {
        match kind {
            "reading-copy" => Some(Self::ReadingCopy(ReadingCopyId::from(id))),
            _ => None,
        }
    }
}

fn to_subject(dto: SubjectDTO) -> Subject {
    match dto {
        SubjectDTO::ReadingCopy(id) => Subject::ReadingCopy(ReadingCopyId::from(id)),
    }
}

/// What joining led to: what is now open to whoever joined, and a guest's own link, told this once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    pub subject: Subject,
    pub subject_name: String,
    pub personal_link: Option<String>,
    pub mailed: bool,
}

/// What a link leads to, as the server tells it.
pub fn to_invited_to(dto: InvitedToDTO) -> Result<InvitedTo, ApiError> {
    Ok(match dto {
        InvitedToDTO::AlreadyMember { project, subject } => InvitedTo::AlreadyMember {
            project: ProjectId::from(project),
            subject: crate::guests::model::to_subject(subject),
        },
        InvitedToDTO::Open {
            shared_by,
            subject_name,
            open_until,
            asks_password,
            email,
            for_account,
        } => InvitedTo::Open {
            shared_by,
            subject_name,
            open_until: open_until.as_deref().map(moment).transpose()?,
            asks_password,
            email,
            for_account,
        },
        InvitedToDTO::Full => InvitedTo::Full,
        InvitedToDTO::Closed => InvitedTo::Closed,
    })
}

/// Someone who joined a copy, as its owners and authors find them: how they are reached,
/// the link they came through, when they joined, and since when they are shut out, if they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedGuest {
    pub guest: GuestId,
    /// The name they go by, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub reached: Reached,
    pub through: Through,
    pub joined_at: OffsetDateTime,
    pub shut_out_at: Option<OffsetDateTime>,
    /// Whether the mail went out, for a guest just sent a new link; none for every other one.
    pub sent_again: Option<bool>,
}

/// What told apart the link someone came through: what it was for, the address it was made for,
/// or that it was made for the account that joined, told by a notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Through {
    Purpose(String),
    Address(String),
    Account,
}

/// How someone who joined may be reached: through their account, by the address they left, or not at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reached {
    WithAccount,
    ByEmail,
    NoWay,
}

impl JoinedGuest {
    pub fn is_shut_out(&self) -> bool {
        self.shut_out_at.is_some()
    }

    /// Whether they may be sent a new link of their own: they left an address, and are not shut out.
    pub fn may_be_sent_link_again(&self) -> bool {
        self.reached == Reached::ByEmail && !self.is_shut_out()
    }
}

/// Someone who joined, as the server lists them.
pub fn to_joined_guest(dto: JoinedGuestDTO) -> Result<JoinedGuest, ApiError> {
    Ok(JoinedGuest {
        guest: GuestId::from(dto.guest),
        name: dto.name,
        reached: match (dto.with_account, dto.left_email) {
            (true, _) => Reached::WithAccount,
            (false, true) => Reached::ByEmail,
            (false, false) => Reached::NoWay,
        },
        through: match dto.through {
            ThroughDTO::Purpose(purpose) => Through::Purpose(purpose),
            ThroughDTO::Address(email) => Through::Address(email),
            ThroughDTO::Account => Through::Account,
        },
        joined_at: moment(&dto.joined_at)?,
        shut_out_at: dto.shut_out_at.as_deref().map(moment).transpose()?,
        sent_again: None,
    })
}

/// Someone the owners and authors may invite again: the name they joined with, the copies they joined,
/// when they were last contacted, and the address only where owners or authors invited it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownGuest {
    pub id: KnownGuestId,
    /// The name they joined with, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub with_account: bool,
    pub copies: Vec<ReadingCopyId>,
    pub last_contacted_at: OffsetDateTime,
    pub invited_address: Option<String>,
    /// Where they stand in the copy the dialog is about; none if they are neither invited to it nor in it.
    pub in_reading_copy: Option<InReadingCopy>,
}

/// Where a known guest stands in a reading copy: invited to it and not joined yet, or joined it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InReadingCopy {
    Invited,
    Joined,
}

fn to_in_reading_copy(dto: InSubjectDTO) -> InReadingCopy {
    match dto {
        InSubjectDTO::Invited => InReadingCopy::Invited,
        InSubjectDTO::Joined => InReadingCopy::Joined,
    }
}

/// A known guest as the server lists them.
pub fn to_known_guest(dto: KnownGuestDTO) -> Result<KnownGuest, ApiError> {
    Ok(KnownGuest {
        id: KnownGuestId::from(dto.id),
        name: dto.name,
        with_account: dto.with_account,
        copies: dto.copies.into_iter().map(ReadingCopyId::from).collect(),
        last_contacted_at: moment(&dto.last_contacted_at)?,
        invited_address: dto.invited_address,
        in_reading_copy: dto.in_subject.map(crate::guests::model::to_in_reading_copy),
    })
}

/// What an account joined through a link, as it finds it among what is shared with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedSubject {
    pub subject: Subject,
    pub subject_name: String,
    /// The name of the work it is of, where it is known.
    pub work_name: Option<String>,
    pub shared_by: Option<String>,
    pub open_until: Option<OffsetDateTime>,
    pub joined_at: OffsetDateTime,
}

/// What an account joined, as the server lists it.
pub fn to_joined_subject(dto: JoinedSubjectDTO) -> Result<JoinedSubject, ApiError> {
    Ok(JoinedSubject {
        subject: crate::guests::model::to_subject(dto.subject),
        subject_name: dto.subject_name,
        work_name: dto.work_name,
        shared_by: dto.shared_by,
        open_until: dto.open_until.as_deref().map(moment).transpose()?,
        joined_at: moment(&dto.joined_at)?,
    })
}

/// What joining led to, as the server tells it.
pub fn to_joined(dto: JoinedDTO) -> Joined {
    Joined {
        subject: crate::guests::model::to_subject(dto.subject),
        subject_name: dto.subject_name,
        personal_link: dto.personal_link,
        mailed: dto.mailed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn an_invitation(joined: u32, at_most: Option<u32>) -> GuestInvitation {
        GuestInvitation {
            id: GuestInvitationId::from("invitation_1".to_owned()),
            meant: Meant::Anyone {
                purpose: "For Lena".to_owned(),
                at_most,
            },
            token: Some("token".to_owned()),
            joined,
            asks_password: false,
            issued_at: OffsetDateTime::UNIX_EPOCH,
            withdrawn_at: None,
        }
    }

    fn listed(meant: MeantDTO) -> GuestInvitationDTO {
        GuestInvitationDTO {
            id: "invitation_1".to_owned(),
            meant,
            token: Some("token".to_owned()),
            joined: 0,
            asks_password: false,
            issued_at: "2026-12-07T10:00:00Z".to_owned(),
            withdrawn_at: None,
        }
    }

    #[test]
    fn an_invitation_is_full_once_as_many_joined_as_it_was_made_for_and_never_without_a_limit() {
        // expect: full only with a limit reached
        assert!(an_invitation(1, Some(1)).is_full());
        assert!(!an_invitation(2, Some(3)).is_full());
        assert!(!an_invitation(40, None).is_full());
    }

    #[test]
    fn an_invitation_awaits_its_person_while_meant_for_an_address_and_nobody_joined() {
        // given: an invitation meant for lena's address, nobody joined yet
        let for_lena = GuestInvitation {
            meant: Meant::Address {
                email: "lena@example.org".to_owned(),
                known: false,
            },
            ..an_invitation(0, None)
        };

        // expect: it awaits her until she joined, lets one join, and one for anyone never awaits anyone
        assert!(for_lena.awaits_its_person());
        assert_eq!(for_lena.meant.at_most(), Some(1));
        assert!(
            !GuestInvitation {
                joined: 1,
                ..for_lena
            }
            .awaits_its_person()
        );
        assert!(!an_invitation(0, Some(1)).awaits_its_person());
        // and: one for a known guest's own address awaits them too, while one for an account is told by a notice
        assert!(
            GuestInvitation {
                meant: Meant::KnownGuest {
                    name: Some("Prim".to_owned())
                },
                ..an_invitation(0, None)
            }
            .awaits_its_person()
        );
        assert!(
            !GuestInvitation {
                meant: Meant::Account {
                    name: Some("Priya".to_owned())
                },
                ..an_invitation(0, None)
            }
            .awaits_its_person()
        );
    }

    #[test]
    fn an_invitation_listed_is_meant_for_its_purpose_or_its_address() {
        // given: one listed for the writing group, one for lena's address
        let for_group = crate::guests::model::to_guest_invitation(listed(MeantDTO::Anyone {
            purpose: "Writing group".to_owned(),
            at_most: Some(3),
        }))
        .expect("one for anyone reads");
        let for_lena = crate::guests::model::to_guest_invitation(listed(MeantDTO::Address {
            email: "lena@example.org".to_owned(),
            known: false,
        }))
        .expect("one for an address reads");

        // expect: each is meant for whom it says, named so
        assert_eq!(
            for_group.meant,
            Meant::Anyone {
                purpose: "Writing group".to_owned(),
                at_most: Some(3)
            }
        );
        assert_eq!(for_group.meant.named(), Some("Writing group"));
        assert_eq!(
            for_lena.meant,
            Meant::Address {
                email: "lena@example.org".to_owned(),
                known: false
            }
        );
        assert_eq!(for_lena.meant.named(), Some("lena@example.org"));
    }

    #[test]
    fn an_invitation_to_a_known_guest_is_named_by_whom_it_was_made_for_and_told_so() {
        // given: one listed for priyanka's address, known, one for prim's own address, and one for priya's account
        let read = |meant| {
            crate::guests::model::to_guest_invitation(listed(meant))
                .expect("one for a known guest reads")
                .meant
        };
        let for_priyanka = read(MeantDTO::Address {
            email: "priyanka@example.org".to_owned(),
            known: true,
        });
        let for_prim = read(MeantDTO::KnownGuest {
            name: Some("Prim".to_owned()),
        });
        let for_priya = read(MeantDTO::Account {
            name: Some("Priya".to_owned()),
        });
        let for_one_gone = read(MeantDTO::Account { name: None });

        // expect: each is named by the address invited, or by the name, and none once the account is gone
        assert_eq!(for_priyanka.named(), Some("priyanka@example.org"));
        assert_eq!(for_prim.named(), Some("Prim"));
        assert_eq!(for_priya.named(), Some("Priya"));
        assert_eq!(for_one_gone.named(), None);
        // and: the two by address are for known guests, the account told by a notice
        assert!(for_priyanka.is_for_a_known_guest() && for_prim.is_for_a_known_guest());
        assert!(for_priya.is_told_by_a_notice() && !for_prim.is_told_by_a_notice());
    }
}
