use access::AccessError;
use accounts_support::AccountsError;
use authorizing::AuthorizerError;
use blocks_support::KnownBlocksError;
use email::InvalidEmailAddress;
use eventsourcing::ServiceError;
use ids::InvalidId;
use limits::{LimitReached, ThrottlesError};
use projects_support::ProjectsError;
use readings_support::ReadingCopiesError;
use thiserror::Error;
use time::Duration;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::guest::GuestRefused;
use crate::guest_name::InvalidGuestName;
use crate::invitation::{GuestInvitationRefused, InvalidPurpose};
use crate::known_project_guest::KnownProjectGuestRefused;
use crate::secrets::InvalidPassword;

#[derive(Debug, Error)]
pub enum GuestsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    InvalidPurpose(#[from] InvalidPurpose),
    #[error(transparent)]
    InvalidPassword(#[from] InvalidPassword),
    #[error("an invitation lets at least one join through it, or anyone")]
    NobodyMayJoin,
    #[error("at most {max} people are invited at once, got {actual}")]
    TooManyPeople { max: usize, actual: usize },
    #[error("only an invitation meant for an address is mailed to it")]
    NotForAnAddress,
    #[error("there is no such subject")]
    SubjectNotThere,
    #[error("the subject is closed, so nobody may join it any more")]
    SubjectClosed,
    #[error("only the owners and authors of a project invite guests to it")]
    InvitationsForAuthors,
    #[error("there is no such invitation")]
    InvitationNotThere,
    #[error("no guest was given that link")]
    GuestNotThere,
    #[error("no guest's session runs with that token")]
    NoSession,
    #[error("the project knows the guest by no address, so they consent to nothing there")]
    NotKnownToProject,
    #[error(transparent)]
    InvalidName(#[from] InvalidGuestName),
    #[error(transparent)]
    InvalidEmail(#[from] InvalidEmailAddress),
    #[error("the password does not fit")]
    PasswordWrong,
    #[error("too many wrong passwords were tried; the next try waits")]
    TriesHeldBack { wait: Duration },
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
    #[error("as many joined through the invitation as it lets in")]
    InvitationFull,
    #[error("a member of the project reads its subjects there, and joins none of them as a guest")]
    AlreadyMember,
    #[error("the owners or authors shut this guest out of what they joined")]
    ShutOut,
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    AccountNames(#[from] AccountsError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    ReadingCopies(#[from] ReadingCopiesError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Blocks(#[from] KnownBlocksError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    Events(ServiceError<GuestInvitationRefused>),
    #[error(transparent)]
    GuestEvents(#[from] ServiceError<GuestRefused>),
    #[error(transparent)]
    KnownProjectGuestEvents(#[from] ServiceError<KnownProjectGuestRefused>),
}

/// An invitation not issued yet, gone, or ended is not there; one full is full.
impl From<ServiceError<GuestInvitationRefused>> for GuestsError {
    fn from(failure: ServiceError<GuestInvitationRefused>) -> Self {
        match failure {
            ServiceError::NotFound { .. }
            | ServiceError::Refused(
                GuestInvitationRefused::NotIssuedYet | GuestInvitationRefused::Ended,
            ) => GuestsError::InvitationNotThere,
            ServiceError::Refused(GuestInvitationRefused::Full) => GuestsError::InvitationFull,
            failure => GuestsError::Events(failure),
        }
    }
}

impl LostRace for GuestsError {
    fn lost_race(&self) -> bool {
        match self {
            GuestsError::Events(failure) => failure.lost_race(),
            GuestsError::GuestEvents(failure) => failure.lost_race(),
            _ => false,
        }
    }
}
