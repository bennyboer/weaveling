use guests_contract::{
    GuestInvitationDTO, InvitedToDTO, IssuedInvitationResponse, JoinedDTO, JoinedGuestDTO,
    JoinedSubjectDTO, SubjectDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::http::ApiError;

/// A link to a reading copy, as owners and authors find it listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestInvitation {
    pub id: String,
    pub purpose: String,
    /// What the link's address ends with; none once it is withdrawn, as it leads nowhere any more.
    pub token: Option<String>,
    pub joined: u32,
    pub at_most: Option<u32>,
    pub asks_password: bool,
    pub issued_at: OffsetDateTime,
    pub withdrawn_at: Option<OffsetDateTime>,
    /// The address it was made for; none for a link made to be passed on by hand.
    pub email: Option<String>,
    /// Whether its mail went out, for a link just made for an address; none for every other link.
    pub mailed: Option<bool>,
}

impl GuestInvitation {
    /// Whether the invitation still stands: not withdrawn.
    pub fn stands(&self) -> bool {
        self.withdrawn_at.is_none()
    }

    /// Whether as many joined as it was made for.
    pub fn is_full(&self) -> bool {
        self.at_most.is_some_and(|at_most| self.joined >= at_most)
    }

    /// Whether it was made for one address, and nobody joined through it yet.
    pub fn awaits_its_person(&self) -> bool {
        self.email.is_some() && self.joined == 0
    }
}

impl TryFrom<IssuedInvitationResponse> for GuestInvitation {
    type Error = ApiError;

    fn try_from(issued: IssuedInvitationResponse) -> Result<Self, ApiError> {
        Ok(Self {
            mailed: issued.mailed,
            ..Self::try_from(issued.invitation)?
        })
    }
}

impl TryFrom<GuestInvitationDTO> for GuestInvitation {
    type Error = ApiError;

    fn try_from(dto: GuestInvitationDTO) -> Result<Self, ApiError> {
        Ok(Self {
            email: dto.email,
            mailed: None,
            id: dto.id,
            purpose: dto.purpose,
            token: dto.token,
            joined: dto.joined,
            at_most: dto.at_most,
            asks_password: dto.asks_password,
            issued_at: moment(&dto.issued_at)?,
            withdrawn_at: dto.withdrawn_at.as_deref().map(moment).transpose()?,
        })
    }
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

/// What a link leads to, as whoever follows it is told before joining.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvitedTo {
    /// Whoever follows it is a member of the project, and reads the subject there.
    AlreadyMember {
        project: String,
        subject: Subject,
    },
    Open {
        shared_by: Option<String>,
        subject_name: String,
        open_until: Option<OffsetDateTime>,
        asks_password: bool,
        /// The address the link was made for; none for a link passed on by hand.
        email: Option<String>,
    },
    Full,
    Closed,
}

/// What a link lets whoever joins read and comment on: for now a reading copy, by its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    ReadingCopy(String),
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
            Self::ReadingCopy(id) => id,
        }
    }

    /// The subject an address names by its kind and its id; none for a kind not known.
    pub fn addressed(kind: &str, id: String) -> Option<Self> {
        match kind {
            "reading-copy" => Some(Self::ReadingCopy(id)),
            _ => None,
        }
    }
}

impl From<SubjectDTO> for Subject {
    fn from(dto: SubjectDTO) -> Self {
        match dto {
            SubjectDTO::ReadingCopy(id) => Self::ReadingCopy(id),
        }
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

impl TryFrom<InvitedToDTO> for InvitedTo {
    type Error = ApiError;

    fn try_from(dto: InvitedToDTO) -> Result<Self, ApiError> {
        Ok(match dto {
            InvitedToDTO::AlreadyMember { project, subject } => Self::AlreadyMember {
                project,
                subject: Subject::from(subject),
            },
            InvitedToDTO::Open {
                shared_by,
                subject_name,
                open_until,
                asks_password,
                email,
            } => Self::Open {
                shared_by,
                subject_name,
                open_until: open_until.as_deref().map(moment).transpose()?,
                asks_password,
                email,
            },
            InvitedToDTO::Full => Self::Full,
            InvitedToDTO::Closed => Self::Closed,
        })
    }
}

/// Someone who joined a copy, as its owners and authors find them: how they are reached,
/// the link they came through, when they joined, and since when they are shut out, if they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinedGuest {
    pub guest: String,
    /// The name they go by, or an account's; none once that account is deleted.
    pub name: Option<String>,
    pub reached: Reached,
    pub through: String,
    pub joined_at: OffsetDateTime,
    pub shut_out_at: Option<OffsetDateTime>,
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
}

impl TryFrom<JoinedGuestDTO> for JoinedGuest {
    type Error = ApiError;

    fn try_from(dto: JoinedGuestDTO) -> Result<Self, ApiError> {
        Ok(Self {
            guest: dto.guest,
            name: dto.name,
            reached: match (dto.with_account, dto.left_email) {
                (true, _) => Reached::WithAccount,
                (false, true) => Reached::ByEmail,
                (false, false) => Reached::NoWay,
            },
            through: dto.through,
            joined_at: moment(&dto.joined_at)?,
            shut_out_at: dto.shut_out_at.as_deref().map(moment).transpose()?,
        })
    }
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

impl TryFrom<JoinedSubjectDTO> for JoinedSubject {
    type Error = ApiError;

    fn try_from(dto: JoinedSubjectDTO) -> Result<Self, ApiError> {
        Ok(Self {
            subject: Subject::from(dto.subject),
            subject_name: dto.subject_name,
            work_name: dto.work_name,
            shared_by: dto.shared_by,
            open_until: dto.open_until.as_deref().map(moment).transpose()?,
            joined_at: moment(&dto.joined_at)?,
        })
    }
}

impl From<JoinedDTO> for Joined {
    fn from(dto: JoinedDTO) -> Self {
        Self {
            subject: Subject::from(dto.subject),
            subject_name: dto.subject_name,
            personal_link: dto.personal_link,
            mailed: dto.mailed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_link(joined: u32, at_most: Option<u32>) -> GuestInvitation {
        GuestInvitation {
            id: "link_1".to_owned(),
            purpose: "For Lena".to_owned(),
            token: Some("token".to_owned()),
            joined,
            at_most,
            asks_password: false,
            issued_at: OffsetDateTime::UNIX_EPOCH,
            withdrawn_at: None,
            email: None,
            mailed: None,
        }
    }

    #[test]
    fn a_link_is_full_once_as_many_joined_as_it_was_made_for_and_never_without_a_limit() {
        // expect: full only with a limit reached
        assert!(a_link(1, Some(1)).is_full());
        assert!(!a_link(2, Some(3)).is_full());
        assert!(!a_link(40, None).is_full());
    }

    #[test]
    fn a_link_awaits_its_person_while_made_for_an_address_and_nobody_joined() {
        // given: a link made for lena's address, nobody joined yet
        let for_lena = GuestInvitation {
            email: Some("lena@example.org".to_owned()),
            ..a_link(0, Some(1))
        };

        // expect: it awaits her until she joined, and a link passed on by hand never awaits anyone
        assert!(for_lena.awaits_its_person());
        assert!(
            !GuestInvitation {
                joined: 1,
                ..for_lena
            }
            .awaits_its_person()
        );
        assert!(!a_link(0, Some(1)).awaits_its_person());
    }
}
