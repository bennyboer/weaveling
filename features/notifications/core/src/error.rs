use std::convert::Infallible;

use eventsourcing::ServiceError;
use ids::InvalidId;
use thiserror::Error;
use transacting::{Failure, LostRace};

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
    Unsubscription(#[from] ServiceError<Infallible>),
    #[error("the unsubscribe link was not made by this instance")]
    UnknownLink,
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error("the transaction around the change failed")]
    Transaction(#[from] Failure),
}

impl LostRace for NotificationsError {
    fn lost_race(&self) -> bool {
        match self {
            NotificationsError::Events(failure) => failure.lost_race(),
            NotificationsError::Settings(failure) => failure.lost_race(),
            NotificationsError::Unsubscription(failure) => failure.lost_race(),
            _ => false,
        }
    }
}
