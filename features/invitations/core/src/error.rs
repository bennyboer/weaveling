use access::AccessError;
use accounts_support::AccountsError;
use authorizing::AuthorizerError;
use blocks_support::KnownBlocksError;
use email::InvalidEmailAddress;
use eventsourcing::ServiceError;
use ids::InvalidId;
use limits::{LimitReached, ThrottlesError};
use projects_support::ProjectsError;
use thiserror::Error;
use time::Duration;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::invitation::InvitationError;

#[derive(Debug, Error)]
pub enum InvitationsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error("only an operator may do this")]
    NotAnOperator,
    #[error("only an owner of the project may do this")]
    NotAnOwner,
    #[error("there is no such project")]
    ProjectNotThere,
    #[error("this invitation's link leads nowhere, or not any more")]
    InvitationInvalid,
    #[error("this invitation has run out")]
    InvitationExpired,
    #[error("nobody is named to invite")]
    NobodyInvited,
    #[error("at most {max} people are invited at once, got {actual}")]
    TooManyInvited { max: usize, actual: usize },
    #[error("whoever was picked is nobody the inviter works with")]
    NotWorkedWith,
    #[error(transparent)]
    Authorizer(#[from] AuthorizerError),
    #[error(transparent)]
    Access(#[from] AccessError),
    #[error(transparent)]
    InvalidEmail(#[from] InvalidEmailAddress),
    #[error("too many invitations to this address; wait {wait} before inviting it again")]
    Throttled { wait: Duration },
    #[error(transparent)]
    LimitReached(#[from] LimitReached),
    #[error(transparent)]
    Events(#[from] ServiceError<InvitationError>),
    #[error(transparent)]
    Throttles(#[from] ThrottlesError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Blocks(#[from] KnownBlocksError),
    #[error(transparent)]
    Accounts(#[from] AccountsError),
    #[error(transparent)]
    Projects(#[from] ProjectsError),
    #[error(transparent)]
    Tombstones(#[from] TombstonesError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for InvitationsError {
    fn lost_race(&self) -> bool {
        matches!(self, InvitationsError::Events(failure) if failure.lost_race())
    }
}
