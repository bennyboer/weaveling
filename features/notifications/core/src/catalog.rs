use std::error::Error;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::id::NoticeId;
use crate::notice::{About, GuestLink, Notice, ProjectLink, Recipient, Subject};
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

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: the names and email addresses of accounts, and whom each notice is for.
/// `notices` lists each notice: its account, or the guest without an account it is for, its project,
/// its subject, and what it is about.
/// `people` keeps each account's name and email address.
/// `account_languages` keeps the language each account speaks.
/// `project_names` keeps each project's name.
/// `notice_tombstones` and `project_tombstones` keep what is gone, and since when.
/// Kept to show the bell, and to name people and projects in notices and mail.
/// Cleaned up: a notice's row goes with the notice and leaves a tombstone.
/// `forget-notices-of-deleted-account` forgets a deleted account's name, address and language.
/// `notifications-remember-project-names` forgets a deleted project's name.
/// It lays a tombstone for that project.
/// `forget-old-notification-tombstones` forgets tombstones after a while.
#[async_trait]
pub trait NoticeCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &NoticeSummary,
    ) -> Result<(), CatalogError>;

    /// Returns at most `at_most` of the account's notices that reach it by a channel and are not dismissed,
    /// the newest first.
    async fn open_for(
        &self,
        account: &AccountId,
        channel: Channel,
        at_most: u64,
    ) -> Result<Vec<NoticeSummary>, CatalogError>;

    /// Counts the account's notices that reach it by a channel and are not dismissed, however many there are.
    async fn count_open_for(
        &self,
        account: &AccountId,
        channel: Channel,
    ) -> Result<u64, CatalogError>;

    /// Remembers an account's name and address. An address belongs to one account at a time,
    /// so another account remembered with the same address is forgotten.
    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError>;

    /// The people asked for, as far as they are remembered.
    /// A caller holding a transaction passes it, so the read sees what it wrote and needs no second connection.
    async fn people(
        &self,
        within: Option<&mut Transaction>,
        accounts: &[AccountId],
    ) -> Result<Vec<Person>, CatalogError>;

    /// Returns the account remembered with an address, if there is one,
    /// read in the transaction the address is heard of in.
    async fn account_at(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, CatalogError>;

    /// Remembers the language an account speaks, unless a newer one is remembered already.
    async fn remember_language(
        &self,
        transaction: &mut Transaction,
        spoken: &SpokenLanguage,
    ) -> Result<(), CatalogError>;

    /// Returns the language an account speaks, if one is remembered.
    /// A caller holding a transaction passes it, so the read sees what it wrote and needs no second connection.
    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, CatalogError>;

    /// Forgets an account's name, address and language, once its account is deleted.
    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError>;

    /// Returns every notice listed for an account, dismissed or not,
    /// read in the transaction they are forgotten in.
    async fn notices_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Vec<NoticeId>, CatalogError>;

    /// Returns every notice listed about a subject, for whomever, dismissed or not,
    /// read in the transaction they are forgotten in.
    async fn notices_about(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
    ) -> Result<Vec<NoticeId>, CatalogError>;

    /// Returns every notice listed for a guest without an account, dismissed or not,
    /// read in the transaction they are forgotten in.
    async fn notices_of_guest(
        &self,
        transaction: &mut Transaction,
        guest: &GuestLink,
    ) -> Result<Vec<NoticeId>, CatalogError>;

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

    /// Whether the project has a tombstone, as it was deleted.
    /// A caller holding a transaction passes it, so the read sees what it wrote and needs no second connection.
    async fn has_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;

    /// The accounts with a notice about the project not dismissed yet,
    /// read in the transaction its tombstone is laid in.
    async fn accounts_noticed_about(
        &self,
        transaction: &mut Transaction,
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
