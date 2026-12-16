use std::error::Error;

use email::EmailAddress;
use guests_core::{
    CatalogError, InvitedKnownGuest, KnownProjectGuestId, Meant, Purpose, ReadingCopyLink, Subject,
    Through,
};

const A_READING_COPY: &str = "reading_copy";

pub fn unreachable(failure: impl Error + Send + Sync + 'static) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

pub fn unreadable(what: String) -> CatalogError {
    CatalogError::Backend(what.into())
}

/// A subject as its two columns: its kind and its id.
pub fn subject_columns(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::ReadingCopy(copy) => (A_READING_COPY, copy.as_str()),
    }
}

/// A subject read back from its two columns.
pub fn subject_read(kind: &str, id: &str) -> Result<Subject, CatalogError> {
    match kind {
        A_READING_COPY => Ok(Subject::ReadingCopy(ReadingCopyLink::from(id))),
        other => Err(unreadable(format!("{other:?} is no kind of subject"))),
    }
}

/// Subjects as one column: each as its kind and its id, joined by a colon, and set apart by spaces.
pub fn subjects_column(subjects: &[Subject]) -> String {
    subjects
        .iter()
        .map(|subject| {
            let (kind, id) = crate::kept::subject_columns(subject);
            format!("{kind}:{id}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Subjects read back from their column.
pub fn subjects_read(column: &str) -> Result<Vec<Subject>, CatalogError> {
    column
        .split_whitespace()
        .map(|kept| {
            let (kind, id) = kept
                .split_once(':')
                .ok_or_else(|| crate::kept::unreadable(format!("{kept:?} is no subject")))?;
            crate::kept::subject_read(kind, id)
        })
        .collect()
}

const MEANT_FOR_ANYONE: &str = "anyone";
const MEANT_FOR_AN_ADDRESS: &str = "address";

/// Whom an invitation is meant for, as its four columns: `anyone` or `address`, what it is for,
/// the address it is meant for, and how many may join through it at most.
/// A purpose and a limit are kept only for anyone, an address only for one person.
pub struct MeantColumns<'a> {
    pub meant: &'static str,
    pub purpose: Option<&'a str>,
    pub email: Option<&'a str>,
    pub at_most: Option<i32>,
}

pub fn meant_columns(meant: &Meant) -> Result<MeantColumns<'_>, CatalogError> {
    Ok(match meant {
        Meant::ForAnyone { purpose, at_most } => MeantColumns {
            meant: MEANT_FOR_ANYONE,
            purpose: Some(purpose.as_str()),
            email: None,
            at_most: at_most.map(stored).transpose()?,
        },
        Meant::ForAddress(email) => MeantColumns {
            meant: MEANT_FOR_AN_ADDRESS,
            purpose: None,
            email: Some(email.as_str()),
            at_most: None,
        },
    })
}

/// Whom an invitation is meant for, read back from its four columns.
pub fn meant_read(
    meant: &str,
    purpose: Option<String>,
    email: Option<String>,
    at_most: Option<i32>,
) -> Result<Meant, CatalogError> {
    match (meant, purpose, email) {
        (MEANT_FOR_ANYONE, Some(purpose), None) => Ok(Meant::ForAnyone {
            purpose: Purpose::kept(purpose),
            at_most: at_most.map(counted).transpose()?,
        }),
        (MEANT_FOR_AN_ADDRESS, None, Some(email)) => EmailAddress::new(&email)
            .map(Meant::ForAddress)
            .map_err(|_| {
                unreadable(format!(
                    "{email:?} is no address an invitation is meant for"
                ))
            }),
        _ => Err(unreadable(
            "an invitation is meant for anyone or for an address".to_owned(),
        )),
    }
}

/// What told apart the invitation a guest came through, as its three columns: `anyone` or `address`,
/// the purpose it had, and the address it was made for.
pub struct ThroughColumns<'a> {
    pub meant: &'static str,
    pub purpose: Option<&'a str>,
    pub email: Option<&'a str>,
}

pub fn through_columns(through: &Through) -> ThroughColumns<'_> {
    match through {
        Through::Purpose(purpose) => ThroughColumns {
            meant: MEANT_FOR_ANYONE,
            purpose: Some(purpose.as_str()),
            email: None,
        },
        Through::Address(email) => ThroughColumns {
            meant: MEANT_FOR_AN_ADDRESS,
            purpose: None,
            email: Some(email.as_str()),
        },
    }
}

/// What told apart the invitation a guest came through, read back from its three columns.
pub fn through_read(
    meant: &str,
    purpose: Option<String>,
    email: Option<String>,
) -> Result<Through, CatalogError> {
    match (meant, purpose, email) {
        (MEANT_FOR_ANYONE, Some(purpose), None) => Ok(Through::Purpose(Purpose::kept(purpose))),
        (MEANT_FOR_AN_ADDRESS, None, Some(email)) => EmailAddress::new(&email)
            .map(Through::Address)
            .map_err(|_| unreadable(format!("{email:?} is no address a guest came through"))),
        _ => Err(unreadable(
            "a guest came through a purpose or an address".to_owned(),
        )),
    }
}

/// A count kept in an `INTEGER` column.
pub fn counted(stored: i32) -> Result<u32, CatalogError> {
    u32::try_from(stored).map_err(unreachable)
}

/// A count to keep in an `INTEGER` column.
pub fn stored(count: u32) -> Result<i32, CatalogError> {
    i32::try_from(count).map_err(unreachable)
}

/// The known guest an invitation was made for, read back from its two columns; none where none was picked.
pub fn known_read(
    known: Option<String>,
    address_told: Option<bool>,
) -> Result<Option<InvitedKnownGuest>, CatalogError> {
    match (known, address_told) {
        (None, None) => Ok(None),
        (Some(known), Some(address_told)) => Ok(Some(InvitedKnownGuest {
            known: known
                .parse::<KnownProjectGuestId>()
                .map_err(|_| unreadable(format!("{known:?} is no known guest")))?,
            address_told,
        })),
        _ => Err(unreadable(
            "a known guest is kept with whether its address may be told".to_owned(),
        )),
    }
}
