use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{CatalogError, InvitedKnownGuest, KnownProjectGuestId, Meant, Purpose};

pub(crate) const MEANT_FOR_ANYONE: &str = "anyone";
pub(crate) const MEANT_FOR_AN_ADDRESS: &str = "address";
pub(crate) const MEANT_FOR_AN_ACCOUNT: &str = "account";

/// Whom an invitation is meant for, as its five columns: `anyone`, `address` or `account`, what it is for,
/// the address it is meant for, how many may join through it at most, and the account it is meant for.
/// A purpose and a limit are kept only for anyone, an address only for one person, an account only for one.
pub struct MeantColumns<'a> {
    pub meant: &'static str,
    pub purpose: Option<&'a str>,
    pub email: Option<&'a str>,
    pub at_most: Option<i32>,
    pub account: Option<&'a str>,
}

pub fn to_meant_columns(meant: &Meant) -> Result<MeantColumns<'_>, CatalogError> {
    Ok(match meant {
        Meant::ForAnyone { purpose, at_most } => MeantColumns {
            meant: MEANT_FOR_ANYONE,
            purpose: Some(purpose.as_str()),
            email: None,
            at_most: at_most.map(to_stored_count).transpose()?,
            account: None,
        },
        Meant::ForAddress(email) => MeantColumns {
            meant: MEANT_FOR_AN_ADDRESS,
            purpose: None,
            email: Some(email.as_str()),
            at_most: None,
            account: None,
        },
        Meant::ForAccount(account) => MeantColumns {
            meant: MEANT_FOR_AN_ACCOUNT,
            purpose: None,
            email: None,
            at_most: None,
            account: Some(account.as_str()),
        },
    })
}

/// Whom an invitation is meant for, read back from its five columns.
pub fn to_meant(
    meant: &str,
    purpose: Option<String>,
    email: Option<String>,
    at_most: Option<i32>,
    account: Option<String>,
) -> Result<Meant, CatalogError> {
    match (meant, purpose, email, account) {
        (MEANT_FOR_AN_ACCOUNT, None, None, Some(account)) => {
            Ok(Meant::ForAccount(AccountId::from(account.as_str())))
        }
        (MEANT_FOR_ANYONE, Some(purpose), None, None) => Ok(Meant::ForAnyone {
            purpose: Purpose::kept(purpose),
            at_most: at_most.map(to_count).transpose()?,
        }),
        (MEANT_FOR_AN_ADDRESS, None, Some(email), None) => EmailAddress::new(&email)
            .map(Meant::ForAddress)
            .map_err(|_| {
                crate::kept::unreadable(format!(
                    "{email:?} is no address an invitation is meant for"
                ))
            }),
        _ => Err(crate::kept::unreadable(
            "an invitation is meant for anyone, an address or an account".to_owned(),
        )),
    }
}

/// A count kept in an `INTEGER` column.
pub fn to_count(stored: i32) -> Result<u32, CatalogError> {
    u32::try_from(stored).map_err(CatalogError::backend)
}

/// A count to keep in an `INTEGER` column.
pub fn to_stored_count(count: u32) -> Result<i32, CatalogError> {
    i32::try_from(count).map_err(CatalogError::backend)
}

/// The known guest an invitation was made for, read back from its two columns; none where none was picked.
pub fn to_invited_known_guest(
    known: Option<String>,
    address_told: Option<bool>,
) -> Result<Option<InvitedKnownGuest>, CatalogError> {
    match (known, address_told) {
        (None, None) => Ok(None),
        (Some(known), Some(address_told)) => Ok(Some(InvitedKnownGuest {
            known: known
                .parse::<KnownProjectGuestId>()
                .map_err(|_| crate::kept::unreadable(format!("{known:?} is no known guest")))?,
            address_told,
        })),
        _ => Err(crate::kept::unreadable(
            "a known guest is kept with whether its address may be told".to_owned(),
        )),
    }
}
