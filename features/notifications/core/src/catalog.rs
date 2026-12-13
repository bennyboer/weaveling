use std::error::Error;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::address_key::AddressDigest;
use crate::id::NoticeId;
use crate::notice::{About, Notice, ProjectLink, Recipient, Subject};
use crate::settings::{Channel, Channels};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeSummary {
    pub id: NoticeId,
    pub version: Version,
    /// The account it is for; none for a bare address, which is listed only to be forgotten in time.
    pub account: Option<AccountId>,
    pub about: About,
    /// The channels it reaches its account by. The bell shows only those it reaches by the bell;
    /// the others are listed only to be forgotten in time.
    pub channels: Channels,
    pub noted_at: OffsetDateTime,
    pub dismissed_at: Option<OffsetDateTime>,
}

/// An account as heard when it signed up: its name, shown in notices,
/// and its address, never shown, used only to find the account a link made for that address is meant for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: AccountId,
    pub name: String,
    pub email: EmailAddress,
}

/// The language an account speaks, as heard last, with the version of the account that told it.
/// The account's mails go out in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpokenLanguage {
    pub account: AccountId,
    pub version: Version,
    pub language: Language,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectName {
    pub project: ProjectLink,
    pub version: Version,
    pub name: String,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the list of notices could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// Personal data: the names and email addresses of accounts, and whom each notice is for.
/// `notices` lists each notice: its account, project, subject, and what it is about.
/// `people` keeps each account's name and email address.
/// `account_languages` keeps the language each account speaks.
/// `project_names` keeps each project's name.
/// `notice_tombstones` and `project_tombstones` keep what is gone, and since when.
/// `resubscribed_addresses` keeps the digest of each address that resubscribed, and since when.
/// Kept to show the bell, and to name people and projects in notices and mail.
/// Cleaned up: a notice's row goes with the notice and leaves a tombstone.
/// `forget-notices-of-deleted-account` forgets a deleted account's name, address and language.
/// `notifications-remember-project-names` forgets a deleted project's name.
/// It lays a tombstone for that project.
/// `forget-old-notification-tombstones` forgets tombstones after a while.
/// `forget-old-unsubscriptions` forgets a resubscribed address 90 days after it resubscribed.
#[async_trait]
pub trait NoticeCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &NoticeSummary,
    ) -> Result<(), CatalogError>;

    /// Returns the account's notices that reach it by a channel and are not dismissed, newest first.
    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<Vec<NoticeSummary>, CatalogError>;

    /// Remembers an account's name and address. An address belongs to one account at a time,
    /// so another account remembered with the same address is forgotten.
    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError>;

    async fn people(&self, accounts: &[AccountId]) -> Result<Vec<Person>, CatalogError>;

    /// Returns the account remembered with an address, if there is one.
    async fn account_at(&self, email: &EmailAddress) -> Result<Option<AccountId>, CatalogError>;

    /// Remembers the language an account speaks, unless a newer one is remembered already.
    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        spoken: &SpokenLanguage,
    ) -> Result<(), CatalogError>;

    /// Returns the language an account speaks, if one is remembered.
    async fn language_of(&self, account: &AccountId) -> Result<Option<Language>, CatalogError>;

    /// Forgets an account's name, address and language, once its account is deleted.
    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError>;

    /// Returns every notice listed for an account, dismissed or not.
    async fn notices_of(&self, account: &AccountId) -> Result<Vec<NoticeId>, CatalogError>;

    /// Returns every notice listed about a subject, for whomever, dismissed or not.
    async fn notices_about(&self, subject: &Subject) -> Result<Vec<NoticeId>, CatalogError>;

    async fn remember_project_name(
        &self,
        transaction: &mut Transaction,
        named: &ProjectName,
    ) -> Result<(), CatalogError>;

    async fn project_names(
        &self,
        projects: &[ProjectLink],
    ) -> Result<Vec<ProjectName>, CatalogError>;

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn has_project_tombstone(&self, project: &ProjectLink) -> Result<bool, CatalogError>;

    async fn accounts_noticed_about(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError>;

    async fn due_for_forgetting(
        &self,
        dismissed_before: OffsetDateTime,
        noted_before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_notice_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Remembers when an address resubscribed.
    /// An address remembered already keeps the time it was first remembered.
    async fn remember_resubscribed(
        &self,
        transaction: &mut Transaction,
        address: &AddressDigest,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets that an address resubscribed.
    async fn forget_resubscribed(
        &self,
        transaction: &mut Transaction,
        address: &AddressDigest,
    ) -> Result<(), CatalogError>;

    /// Returns the addresses that resubscribed before the time given, a few at most.
    async fn resubscribed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<AddressDigest>, CatalogError>;
}

impl NoticeSummary {
    pub fn of(id: NoticeId, version: Version, notice: &Notice) -> Self {
        Self {
            id,
            version,
            account: match notice.recipient() {
                Recipient::Account(account) => Some(account.clone()),
                Recipient::Address { .. } => None,
            },
            about: notice.about().clone(),
            channels: notice.channels().clone(),
            noted_at: notice.noted_at(),
            dismissed_at: notice.dismissed_at(),
        }
    }
}
