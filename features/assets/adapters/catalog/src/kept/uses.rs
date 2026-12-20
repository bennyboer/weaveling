use assets_core::{CatalogError, Holder, Purpose, ReadingCopyLink, SceneLink};
use eventsourcing::AccountId;

use crate::kept::ACCOUNT;

const SCENE: &str = "scene";
const READING_COPY: &str = "reading_copy";

const ACCOUNT_PICTURE: &str = "account-picture";
const SCENE_IMAGE: &str = "scene-image";
const READING_COPY_IMAGE: &str = "reading-copy-image";

/// How a holder is written: its kind and its id.
pub(crate) fn to_holder_columns(holder: &Holder) -> (&'static str, String) {
    match holder {
        Holder::Account(account) => (ACCOUNT, account.to_string()),
        Holder::Scene(scene) => (SCENE, scene.to_string()),
        Holder::ReadingCopy(copy) => (READING_COPY, copy.to_string()),
    }
}

/// Reads a holder back from its stored kind and id. An unknown kind is an error.
pub(crate) fn to_holder(kind: &str, holder: &str) -> Result<Holder, CatalogError> {
    match kind {
        ACCOUNT => Ok(Holder::Account(AccountId::from(holder))),
        SCENE => Ok(Holder::Scene(SceneLink::from(holder))),
        READING_COPY => Ok(Holder::ReadingCopy(ReadingCopyLink::from(holder))),
        unknown => Err(super::unreadable(format!(
            "no holder is of the kind {unknown}"
        ))),
    }
}

pub(crate) fn to_purpose_column(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::AccountPicture => ACCOUNT_PICTURE,
        Purpose::SceneImage => SCENE_IMAGE,
        Purpose::ReadingCopyImage => READING_COPY_IMAGE,
    }
}

/// Reads a purpose back. An unknown purpose is an error.
pub(crate) fn to_purpose(purpose: &str) -> Result<Purpose, CatalogError> {
    match purpose {
        ACCOUNT_PICTURE => Ok(Purpose::AccountPicture),
        SCENE_IMAGE => Ok(Purpose::SceneImage),
        READING_COPY_IMAGE => Ok(Purpose::ReadingCopyImage),
        unknown => Err(super::unreadable(format!("no asset is used for {unknown}"))),
    }
}
