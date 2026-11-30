use access::AccessError;
use authorizing::AuthorizerError;
use eventsourcing::ServiceError;
use thiserror::Error;
use transacting::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::invitation::{GuestInvitationRefused, InvalidPurpose};
use crate::secrets::InvalidPassword;

#[derive(Debug, Error)]
pub enum GuestsError {
    #[error(transparent)]
    InvalidPurpose(#[from] InvalidPurpose),
    #[error(transparent)]
    InvalidPassword(#[from] InvalidPassword),
    #[error("an invitation lets at least one join through it, or anyone")]
    NobodyMayJoin,
    #[error("there is no such subject")]
    SubjectNotThere,
    #[error("the subject is closed, so nobody may join it any more")]
    SubjectClosed,
    #[error("only the owners and authors of a project invite guests to it")]
    InvitationsForAuthors,
    #[error("there is no such invitation")]
    InvitationNotThere,
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
    #[error(transparent)]
    Events(ServiceError<GuestInvitationRefused>),
}

/// An invitation not issued yet, or gone, is not there.
impl From<ServiceError<GuestInvitationRefused>> for GuestsError {
    fn from(failure: ServiceError<GuestInvitationRefused>) -> Self {
        match failure {
            ServiceError::NotFound { .. }
            | ServiceError::Refused(GuestInvitationRefused::NotIssuedYet) => {
                GuestsError::InvitationNotThere
            }
            failure => GuestsError::Events(failure),
        }
    }
}

impl LostRace for GuestsError {
    fn lost_race(&self) -> bool {
        matches!(self, GuestsError::Events(failure) if failure.lost_race())
    }
}
