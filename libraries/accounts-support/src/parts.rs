use std::collections::HashMap;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::AccountId;
use speech::Language;
use transactions::Transaction;

use crate::AccountsError;

/// An account with the name it signed up with and the address it is reached at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: AccountId,
    pub name: String,
    pub email: EmailAddress,
}

/// The names accounts signed up with.
#[async_trait]
pub trait AccountNames: Send + Sync {
    /// The names of those accounts whose name is kept.
    async fn names_of(
        &self,
        accounts: &[AccountId],
    ) -> Result<HashMap<AccountId, String>, AccountsError>;

    /// The name of an account, if it is kept.
    async fn name_of(&self, account: &AccountId) -> Result<Option<String>, AccountsError> {
        Ok(self
            .names_of(std::slice::from_ref(account))
            .await?
            .remove(account))
    }
}

/// The addresses accounts are reached at.
#[async_trait]
pub trait AccountAddresses: Send + Sync {
    /// The address of an account, if one is kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn address_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, AccountsError>;

    /// The account an address belongs to, if one is kept with it.
    async fn account_at(
        &self,
        within: Option<&mut Transaction>,
        address: &EmailAddress,
    ) -> Result<Option<AccountId>, AccountsError>;
}

/// The languages accounts speak.
#[async_trait]
pub trait AccountLanguages: Send + Sync {
    /// The language an account speaks, if one is kept.
    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, AccountsError>;
}

/// The names and addresses of accounts together, for a feature that needs both.
#[async_trait]
pub trait AccountPeople: AccountNames + AccountAddresses {
    /// Those accounts asked for whose name and address are both kept, ordered by account.
    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, AccountsError>;
}
