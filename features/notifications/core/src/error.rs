use accounts_support::AccountsError;
use blocks_support::KnownBlocksError;
use eventsourcing::ServiceError;
use ids::InvalidId;
use projects_support::ProjectsError;
use thiserror::Error;
use tombstones::TombstonesError;
use transactions::{Failure, LostRace};

use crate::catalog::CatalogError;
use crate::notice::NoticeError;
use crate::settings::SettingsError;

#[derive(Debug, Error)]
pub enum NotificationsError {
    #[error(transparent)]
    InvalidId(#[from] InvalidId),
    #[error(transparent)]
    Events(#[from] ServiceError<NoticeError>),
    #[error(transparent)]
    Settings(#[from] ServiceError<SettingsError>),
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
    #[error("the account's address is not known to the notifications yet")]
    AddressNotKnownYet,
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for NotificationsError {
    fn lost_race(&self) -> bool {
        match self {
            NotificationsError::Events(failure) => failure.lost_race(),
            NotificationsError::Settings(failure) => failure.lost_race(),
            _ => false,
        }
    }
}
