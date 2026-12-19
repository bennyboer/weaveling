use accounts_contract::{AccountPageDTO, AccountSummaryDTO, deletion_asked_by, lock_kind, sign_up};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::Page;
use crate::speech::language::Language;

crate::shared::ids::id! {
    /// Names an account.
    AccountId
}

crate::shared::ids::id! {
    /// Names a passkey or a security key of an account.
    KeyId
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedInAccount {
    pub account: AccountId,
    pub name: String,
    pub email: String,
    pub operator: bool,
    pub second_factor: Option<SecondFactorInUse>,
    pub owes_second_factor: bool,
    pub deletion: Option<PendingDeletion>,
    /// The id of the image the account shows as its picture, if it shows one.
    pub picture: Option<String>,
    /// The language the account speaks, once it has one.
    pub language: Option<Language>,
}

/// An account that is marked to be deleted on a certain day.
/// A session that signs in while the deletion is pending is told about it this way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingDeletion {
    pub until: OffsetDateTime,
    pub by_the_operator: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecondFactorInUse {
    pub since: OffsetDateTime,
    pub recovery_codes_left: usize,
    pub answered_by_totp: bool,
    pub answered_by_key: bool,
    pub preferred_way: PreferredWay,
    pub asked_way: SecondStepWay,
}

/// A way to answer the second sign-in step, not counting recovery codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondStepWay {
    Totp,
    Key,
}

/// Which way of the second step the account wants to be asked first.
/// It is either one chosen way or the way that was used last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferredWay {
    Chosen(SecondStepWay),
    LastUsed,
}

/// A key of the account, as its Security page lists it.
/// It is either a passkey that signs in on its own or a key that answers the second step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldKey {
    pub id: KeyId,
    pub name: String,
    pub since: OffsetDateTime,
    pub signs_in_alone: bool,
}

/// The ways an account can sign in, as the operator sees them.
/// The password is not listed, because the account always keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaysIn {
    pub keys: Vec<HeldKey>,
    pub totp_since: Option<OffsetDateTime>,
    pub recovery_codes_left: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInState {
    Unknown,
    Unreachable,
    NoAccounts,
    SignedOut,
    OwingSecondFactor(SignedInAccount),
    DeletionPending(SignedInAccount),
    SignedIn(SignedInAccount),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SigningUp {
    Open,
    ByInvitation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Blank,
    Unreachable,
    SignIn,
    DeletionPending,
    Work,
}

/// Reads how the server lets people sign up; anything it names that is not open is by invitation.
pub fn to_signing_up(told: Option<&str>) -> SigningUp {
    match told {
        None => SigningUp::Open,
        Some(told) => {
            if told == sign_up::OPEN {
                return SigningUp::Open;
            }

            SigningUp::ByInvitation
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedAccount {
    pub id: AccountId,
    pub version: u64,
    pub name: String,
    pub email: String,
    pub verified: bool,
    pub operator: bool,
    pub signed_up_at: OffsetDateTime,
    pub lock: Option<OperatorLock>,
    pub second_factor: bool,
    pub deletion: Option<PendingDeletion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorLock {
    pub reason: String,
    pub since: OffsetDateTime,
}

/// One page of the accounts on the instance.
pub type AccountPage = Page<ListedAccount>;

pub fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

pub fn to_listed_account(summary: AccountSummaryDTO) -> Result<ListedAccount, ApiError> {
    let lock = summary
        .locks
        .into_iter()
        .find(|lock| lock.kind == lock_kind::OPERATOR)
        .map(|lock| {
            Ok::<_, ApiError>(OperatorLock {
                reason: lock.reason,
                since: moment(&lock.since)?,
            })
        })
        .transpose()?;

    Ok(ListedAccount {
        id: AccountId::from(summary.id),
        version: summary.version,
        name: summary.name,
        email: summary.email,
        verified: summary.verified,
        operator: summary.operator,
        signed_up_at: moment(&summary.signed_up_at)?,
        lock,
        second_factor: summary.second_factor,
        deletion: summary
            .deletion
            .map(|deletion| {
                Ok::<_, ApiError>(PendingDeletion {
                    until: moment(&deletion.until)?,
                    by_the_operator: deletion.by == deletion_asked_by::OPERATOR,
                })
            })
            .transpose()?,
    })
}

pub fn to_account_page(page: AccountPageDTO) -> Result<AccountPage, ApiError> {
    Ok(AccountPage {
        items: page
            .accounts
            .into_iter()
            .map(crate::accounts::model::to_listed_account)
            .collect::<Result<_, _>>()?,
        next: page.next,
    })
}

#[cfg(test)]
mod tests {
    use accounts_contract::LockDTO;
    use time::macros::datetime;

    use super::*;

    fn an_account_of_ada(locks: Vec<LockDTO>) -> AccountSummaryDTO {
        AccountSummaryDTO {
            second_factor: false,
            id: "account_1".to_owned(),
            version: 4,
            name: "Ada".to_owned(),
            email: "ada@example.com".to_owned(),
            verified: true,
            operator: false,
            signed_up_at: "2026-10-23T08:00:00Z".to_owned(),
            locks,
            deletion: None,
        }
    }

    #[test]
    fn an_account_to_be_deleted_is_listed_with_its_day_and_who_asked() {
        // when: an account the operator marked is read
        let page = to_account_page(AccountPageDTO {
            accounts: vec![AccountSummaryDTO {
                deletion: Some(accounts_contract::DeletionDTO {
                    until: "2026-12-09T10:00:00Z".to_owned(),
                    by: deletion_asked_by::OPERATOR.to_owned(),
                }),
                ..an_account_of_ada(Vec::new())
            }],
            next: None,
        })
        .expect("a page the server sends is readable");

        // then: it is listed to be deleted on its day, as the operator asked
        assert_eq!(
            page.items[0].deletion,
            Some(PendingDeletion {
                until: datetime!(2026-12-09 10:00 UTC),
                by_the_operator: true,
            })
        );
    }

    #[test]
    fn an_account_is_listed_as_the_server_told_it() {
        // when: a page of one account the operator locked is read
        let page = to_account_page(AccountPageDTO {
            accounts: vec![an_account_of_ada(vec![LockDTO {
                kind: "operator".to_owned(),
                reason: "Sent spam.".to_owned(),
                since: "2026-10-23T09:30:00Z".to_owned(),
            }])],
            next: Some("account_1".to_owned()),
        })
        .expect("a page the server sends is readable");

        // then: it lists the account, its lock and the next page as told
        assert_eq!(
            page,
            AccountPage {
                items: vec![ListedAccount {
                    id: AccountId::from("account_1".to_owned()),
                    version: 4,
                    name: "Ada".to_owned(),
                    email: "ada@example.com".to_owned(),
                    verified: true,
                    operator: false,
                    signed_up_at: datetime!(2026-10-23 08:00 UTC),
                    lock: Some(OperatorLock {
                        reason: "Sent spam.".to_owned(),
                        since: datetime!(2026-10-23 09:30 UTC),
                    }),
                    second_factor: false,
                    deletion: None,
                }],
                next: Some("account_1".to_owned()),
            }
        );
    }

    #[test]
    fn only_the_operators_lock_is_shown_as_one() {
        // when: a page of one account pending deletion is read
        let page = to_account_page(AccountPageDTO {
            accounts: vec![an_account_of_ada(vec![LockDTO {
                kind: "pending-deletion".to_owned(),
                reason: "Asked to be deleted.".to_owned(),
                since: "2026-10-23T09:30:00Z".to_owned(),
            }])],
            next: None,
        })
        .expect("a page the server sends is readable");

        // then: the account is listed with no lock
        assert_eq!(page.items[0].lock, None);
    }

    #[test]
    fn a_moment_that_is_no_moment_is_unexpected() {
        // given: an account signed up at no moment
        let mut broken = an_account_of_ada(vec![]);
        broken.signed_up_at = "yesterday".to_owned();

        // then: a page of it is unexpected
        assert_eq!(
            to_account_page(AccountPageDTO {
                accounts: vec![broken],
                next: None,
            }),
            Err(ApiError::Unexpected)
        );
    }

    #[test]
    fn signing_up_is_open_unless_the_server_says_otherwise_and_closed_for_anything_unknown() {
        // expect: signing up is open when told so or told nothing
        assert_eq!(to_signing_up(None), SigningUp::Open);
        assert_eq!(to_signing_up(Some("open")), SigningUp::Open);
        // and: by invitation when told so
        assert_eq!(to_signing_up(Some("invitation")), SigningUp::ByInvitation);
        // and: by invitation when told anything unknown
        assert_eq!(
            to_signing_up(Some("by-application")),
            SigningUp::ByInvitation,
            "a way in this page does not know is no reason to offer the open one"
        );
    }
}
