use email::EmailAddress;
use guests_core::{CatalogError, Purpose, Through};

use crate::kept::guest_invitations::{
    MEANT_FOR_AN_ACCOUNT, MEANT_FOR_AN_ADDRESS, MEANT_FOR_ANYONE,
};

/// What told apart the invitation a guest came through, as its three columns: `anyone`, `address` or `account`,
/// the purpose it had, and the address it was made for.
pub struct ThroughColumns<'a> {
    pub meant: &'static str,
    pub purpose: Option<&'a str>,
    pub email: Option<&'a str>,
}

pub fn to_through_columns(through: &Through) -> ThroughColumns<'_> {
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
        Through::Account => ThroughColumns {
            meant: MEANT_FOR_AN_ACCOUNT,
            purpose: None,
            email: None,
        },
    }
}

/// What told apart the invitation a guest came through, read back from its three columns.
pub fn to_through(
    meant: &str,
    purpose: Option<String>,
    email: Option<String>,
) -> Result<Through, CatalogError> {
    match (meant, purpose, email) {
        (MEANT_FOR_ANYONE, Some(purpose), None) => Ok(Through::Purpose(Purpose::kept(purpose))),
        (MEANT_FOR_AN_ACCOUNT, None, None) => Ok(Through::Account),
        (MEANT_FOR_AN_ADDRESS, None, Some(email)) => EmailAddress::new(&email)
            .map(Through::Address)
            .map_err(|_| {
                crate::kept::unreadable(format!("{email:?} is no address a guest came through"))
            }),
        _ => Err(crate::kept::unreadable(
            "a guest came through a purpose, an address or a notice to an account".to_owned(),
        )),
    }
}
