use std::error::Error;

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use speech::Language;
use thiserror::Error;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::id::NoticeId;
use crate::notice::{About, Gone, GuestLink, Notice, ProjectLink, Recipient, Subject};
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

/// The language an account speaks, as heard last, with the version of the account that told it.
/// The account's mails go out in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpokenLanguage {
    pub account: AccountId,
    pub version: Version,
    pub language: Language,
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

/// Personal data: whom each notice is for.
/// Names, addresses and languages of accounts are kept by `accounts-support`.
/// `notices` lists each notice: its account, or the guest without an account it is for, its project,
/// its subject, and what it is about.
/// Names of projects, and the tombstones of deleted projects, are kept by `projects-support`.
/// The notices of a deleted project are listed no more, and are due for forgetting.
/// The feature's `tombstones` keep what is gone, and since when: a notice of the kind `notice`,
/// and a subject or a guest of its own kind.
/// `delivery_claims` keeps each delivery claimed and not yet recorded, with when it was claimed.
/// They keep the invitations, guest invitations and comments that are gone,
/// and the guests without an account who asked to be forgotten, by their id alone.
/// Kept to show the bell, and to name people and projects in notices and mail.
/// Cleaned up: a notice's row goes with the notice and leaves a tombstone.
/// `forget-notices-of-deleted-account` forgets a deleted account's name, address and language.
/// `notifications-remember-project-names` forgets a deleted project's name, and lays a tombstone for it.
/// The listeners that forget the notices about a subject or of a guest lay its tombstone.
/// `forget-old-notification-tombstones` forgets tombstones after a while.
/// A claim goes once its delivery is recorded, or with its notice.
/// `record-claims-held-too-long` records a claim no sender recorded as not delivered.
#[async_trait]
pub trait NoticeCatalog: Send + Sync {
    /// Keeps a notice's summary, unless a newer version is kept or its tombstone is laid.
    /// A summary at the version kept is written again, so a rebuild mends what went wrong.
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

    /// Lays a tombstone for what is gone, so no notice about it is noted or listed any more.
    async fn lay_tombstone_of(
        &self,
        transaction: &mut Transaction,
        gone: &Gone,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Whether what a notice may be about has a tombstone, as it is gone.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn has_tombstone_of(
        &self,
        within: Option<&mut Transaction>,
        gone: &Gone,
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

    /// The ids of every notice listed, dismissed or not, that come after `after`,
    /// at most `at_most` of them, in the order of their ids' bytes.
    async fn ids_after(
        &self,
        after: Option<NoticeId>,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, CatalogError>;

    /// How many notices are listed, dismissed or not.
    async fn count(&self) -> Result<u64, CatalogError>;

    /// Remembers that a notice's delivery by a channel was claimed at a time.
    /// It is kept until the delivery is recorded, so a claim never recorded can be found.
    async fn remember_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets a claim once the delivery it was made for is recorded.
    async fn forget_claim(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        channel: Channel,
    ) -> Result<(), CatalogError>;

    /// The claims made before a time and not yet recorded, the oldest first, no more than `at_most`.
    async fn claimed_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<(NoticeId, Channel)>, CatalogError>;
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
