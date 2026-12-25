use std::fmt::Display;
use std::str::FromStr;

use email::EmailAddress;
use guests_core::{ReadingCopyLink, Subject};
use serde::{Deserialize, Serialize};
use snapshots::Unreadable;

#[derive(Serialize, Deserialize)]
pub(crate) enum WrittenSubject {
    ReadingCopy(String),
}

impl From<&Subject> for WrittenSubject {
    fn from(subject: &Subject) -> Self {
        match subject {
            Subject::ReadingCopy(copy) => Self::ReadingCopy(copy.as_str().to_owned()),
        }
    }
}

impl From<WrittenSubject> for Subject {
    fn from(written: WrittenSubject) -> Self {
        match written {
            WrittenSubject::ReadingCopy(copy) => {
                Self::ReadingCopy(ReadingCopyLink::from(copy.as_str()))
            }
        }
    }
}

pub(crate) fn id<T>(written: &str) -> Result<T, Unreadable>
where
    T: FromStr,
    T::Err: Display,
{
    written.parse().map_err(|invalid| Unreadable {
        why: format!("{written:?} is no id: {invalid}"),
    })
}

pub(crate) fn address(written: &str) -> Result<EmailAddress, Unreadable> {
    EmailAddress::new(written).map_err(|invalid| Unreadable {
        why: format!("{written:?} is no address: {invalid}"),
    })
}
