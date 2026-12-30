use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use accounts_support::{AccountLanguages, AccountPeople, KnownAccounts, Person};
use blocks_support::{Block, BlockedBy, BlockedFrom, BlockedSubject, KeepsBlocks, KnownBlocks};
use clock::Clock;
use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing,
    Version,
};
use projects_support::{KeepsProjects, KnownProjects, ProjectNames};
use speech::Language;
use time::{Duration, OffsetDateTime};
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use email::{AddressDigest, AddressKey};

use crate::catalog::{NoticeCatalog, NoticeSummary, SpokenLanguage};
use crate::error::NotificationsError;
use crate::id::NoticeId;
use crate::mailing::NoticeMailing;
use crate::notice::{
    About, Gone, GuestLink, KIND, Notice, NoticeCommand, NoticeError, NoticeEvent, ProjectLink,
    Recipient, Subject, Undelivered,
};
use crate::settings::{
    Channel, Channels, NoticeKind, NotificationSettings, SETTINGS_KIND, SettingsCommand,
    SettingsError, SettingsEvent,
};
use email::UnsubscribeToken;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    pub people: HashMap<AccountId, String>,
    pub projects: HashMap<ProjectLink, String>,
}

pub const DISMISSED_KEPT_FOR: Duration = Duration::days(30);
pub const UNDISMISSED_KEPT_FOR: Duration = Duration::days(90);

/// How long a delivery may stay claimed without its outcome recorded.
/// It is well above how long sending a mail takes at most.
/// So a claim older than this belongs to a sender that stopped before it recorded anything.
pub const CLAIMS_HELD_AT_MOST: Duration = Duration::hours(1);

/// How many of an account's open notices are listed at most, the newest first.
pub const OPEN_LISTED_AT_MOST: u64 = 50;

/// What notifications keeps of its own: the events of notices and of settings, the list of notices,
/// what it keeps of the accounts and the projects, the tombstones of what is gone, and the transactions they are written in.
pub struct NotificationStores {
    pub notice_store: Arc<dyn EventStore<NoticeEvent>>,
    pub settings_store: Arc<dyn EventStore<SettingsEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn NoticeCatalog>,
    pub accounts: AccountParts,
    pub projects: ProjectParts,
    pub tombstones: Arc<dyn Tombstones>,
}

/// What notifications keeps of the accounts: how it is written,
/// and the parts it reads, their names, addresses and languages.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub people: Arc<dyn AccountPeople>,
    pub languages: Arc<dyn AccountLanguages>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part notifications reads.
    pub fn of<T: KnownAccounts + AccountPeople + AccountLanguages + 'static>(
        store: Arc<T>,
    ) -> Self {
        Self {
            kept: store.clone(),
            people: store.clone(),
            languages: store,
        }
    }
}

/// What notifications keeps of the projects: how it is written, and their names it reads.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub names: Arc<dyn ProjectNames>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part notifications reads.
    pub fn of<T: KnownProjects + ProjectNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

#[derive(Clone)]
pub struct NotificationsCore {
    notice_store: Arc<dyn EventStore<NoticeEvent>>,
    settings_store: Arc<dyn EventStore<SettingsEvent>>,
    transactions: Arc<dyn Transactions>,
    notice_events: Arc<EventSourcingService<Notice>>,
    settings_events: Arc<EventSourcingService<NotificationSettings>>,
    address_key: AddressKey,
    catalog: Arc<dyn NoticeCatalog>,
    accounts: AccountParts,
    projects: ProjectParts,
    tombstones: Arc<dyn Tombstones>,
    blocks: Arc<dyn KnownBlocks>,
    clock: Arc<dyn Clock>,
    pub(crate) mailing: Option<NoticeMailing>,
}

impl NotificationsCore {
    pub fn new(
        stores: NotificationStores,
        blocks: Arc<dyn KnownBlocks>,
        clock: Arc<dyn Clock>,
        address_key: AddressKey,
    ) -> Self {
        let NotificationStores {
            notice_store,
            settings_store,
            transactions,
            catalog,
            accounts,
            projects,
            tombstones,
        } = stores;

        Self {
            address_key,
            notice_events: Arc::new(EventSourcingService::new(
                notice_store.clone(),
                clock.clone(),
            )),
            settings_events: Arc::new(EventSourcingService::new(
                settings_store.clone(),
                clock.clone(),
            )),
            notice_store,
            settings_store,
            transactions,
            catalog,
            accounts,
            projects,
            tombstones,
            blocks,
            clock,
            mailing: None,
        }
    }

    /// Notes a notice for its recipient.
    /// An account hears of it by the channels its settings give the notice's kind,
    /// or by the bell where nobody chooses them for it; a bare address only ever by mail.
    /// Nothing is noted where an account's settings give no channel, or where the notice's project is deleted.
    /// Nor is anything noted for an account that blocks what the notice is about:
    /// whoever's doing it tells of is told instead that it was not delivered, as for an address not reached,
    /// so they learn nothing of the block.
    pub async fn note(
        &self,
        within: Option<&mut Transaction>,
        recipient: Recipient,
        about: About,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let id = NoticeId::generate(self.clock.now());

        self.noted_as(within, recipient, about, id).await
    }

    /// Notes a notice for its recipient under an id it is known by, as `note` does, once:
    /// a notice noted under it already, however often its telling is heard, is left as it is.
    pub async fn note_once(
        &self,
        mut within: Option<&mut Transaction>,
        recipient: Recipient,
        about: About,
        id: NoticeId,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let noted = self
            .notice_events
            .latest_if_any(within.as_deref_mut(), &AggregateId::from(&id))
            .await?;
        if noted.is_some() {
            return Ok(None);
        }

        self.noted_as(within, recipient, about, id).await
    }

    async fn noted_as(
        &self,
        within: Option<&mut Transaction>,
        recipient: Recipient,
        about: About,
        id: NoticeId,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .is_blocked_from_inviting(transaction, &recipient, &about)
                .await?
            {
                return Box::pin(self.not_delivered_instead(
                    transaction,
                    &recipient,
                    about.clone(),
                ))
                .await;
            }
            let channels = match (&recipient, about.kind()) {
                (Recipient::Account(account), Some(kind)) => self
                    .settings_for(Some(&mut *transaction), account)
                    .await?
                    .channels_for(kind),
                (Recipient::Account(_), None) => Channels::from([Channel::Bell]),
                (Recipient::Address { .. }, _) => Channels::from([Channel::Mail]),
            };
            if channels.is_empty() {
                return Ok(None);
            }
            if let Some(project) = about.project()
                && self
                    .projects
                    .kept
                    .is_deleted(Some(&mut *transaction), project.as_str())
                    .await?
            {
                return Ok(None);
            }
            if self
                .is_about_what_is_gone(Some(&mut *transaction), &about)
                .await?
            {
                return Ok(None);
            }
            self.notice_events
                .begin(
                    transaction,
                    &AggregateId::from(&id),
                    NoticeCommand::Note {
                        recipient: recipient.clone(),
                        about: Box::new(about.clone()),
                        channels: channels.clone(),
                    },
                    &Agent::System,
                )
                .await?;

            Ok(Some(id))
        })
    }

    pub async fn read(
        &self,
        notice: &str,
        agent: &Agent,
    ) -> Result<Standing<Notice>, NotificationsError> {
        let id: NoticeId = notice.parse()?;
        let standing = self
            .notice_events
            .latest(None, &AggregateId::from(&id))
            .await?;
        self.assert_meant_for(agent, &id, &standing.state)?;

        Ok(standing)
    }

    pub async fn dismiss(
        &self,
        notice: &str,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<(), NotificationsError> {
        let id: NoticeId = notice.parse()?;
        self.read(notice, agent).await?;
        let key = AggregateId::from(&id);
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.notice_events
                    .execute_at(transaction, &key, expected, NoticeCommand::Dismiss, agent)
                    .await?;
                Ok(())
            }
        )
    }

    /// Refuses a notice meant for someone else, as if it were not there.
    fn assert_meant_for(
        &self,
        agent: &Agent,
        id: &NoticeId,
        notice: &Notice,
    ) -> Result<(), NotificationsError> {
        if !notice.is_for(agent) {
            return Err(not_found(id));
        }

        Ok(())
    }

    /// The newest of the agent's notices that reach it by a channel and are not dismissed,
    /// at most `OPEN_LISTED_AT_MOST`, the newest first.
    pub async fn open_for(
        &self,
        agent: &Agent,
        channel: Channel,
    ) -> Result<Vec<NoticeSummary>, NotificationsError> {
        match agent {
            Agent::Account(account) => Ok(self
                .catalog
                .open_for(account, channel, OPEN_LISTED_AT_MOST)
                .await?),
            _ => Ok(Vec::new()),
        }
    }

    /// How many of the agent's notices reach it by a channel and are not dismissed, however many there are.
    pub async fn count_open_for(
        &self,
        agent: &Agent,
        channel: Channel,
    ) -> Result<u64, NotificationsError> {
        match agent {
            Agent::Account(account) => Ok(self.catalog.count_open_for(account, channel).await?),
            _ => Ok(0),
        }
    }

    /// One of the agent's notices, as it is listed while it reaches the agent by a channel and is not dismissed.
    /// A notice dismissed, not coming by that channel, about a deleted project, or meant for someone else
    /// is not there.
    pub async fn open_one(
        &self,
        notice: &str,
        agent: &Agent,
        channel: Channel,
    ) -> Result<NoticeSummary, NotificationsError> {
        let id: NoticeId = notice.parse()?;
        let standing = self.read(notice, agent).await?;
        self.assert_open_by(&id, &standing.state, channel).await?;

        Ok(NoticeSummary::of(id, standing.version, &standing.state))
    }

    /// Refuses a notice that is not open by a channel, as if it were not there.
    async fn assert_open_by(
        &self,
        id: &NoticeId,
        notice: &Notice,
        channel: Channel,
    ) -> Result<(), NotificationsError> {
        if notice.is_dismissed() || !notice.channels().contains(&channel) {
            return Err(not_found(id));
        }
        if let Some(project) = notice.about().project()
            && self
                .projects
                .kept
                .is_deleted(None, project.as_str())
                .await?
        {
            return Err(not_found(id));
        }

        Ok(())
    }

    pub async fn names_in(&self, notices: &[NoticeSummary]) -> Result<Names, NotificationsError> {
        let abouts: Vec<&About> = notices.iter().map(|notice| &notice.about).collect();

        self.names_about(&abouts).await
    }

    async fn names_about(&self, abouts: &[&About]) -> Result<Names, NotificationsError> {
        let accounts: Vec<AccountId> = abouts
            .iter()
            .flat_map(|about| about.accounts())
            .cloned()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let projects: Vec<ProjectLink> = abouts
            .iter()
            .filter_map(|about| about.project())
            .cloned()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let asked: Vec<&str> = projects.iter().map(ProjectLink::as_str).collect();

        Ok(Names {
            people: self.accounts.people.names_of(&accounts).await?,
            projects: self
                .projects
                .names
                .names_of(None, &asked)
                .await?
                .into_iter()
                .map(|(project, name)| (ProjectLink::from(project.as_str()), name))
                .collect(),
        })
    }

    /// Mails a notice that awaits going out by mail, and records whether it went out.
    /// When a notice for a bare address does not go out, the account whose doing it tells of
    /// is told so by the bell, in the same transaction. The answer is that notice, if one is noted.
    /// A notice for a bare address is forgotten in that transaction too, whether it went out or not,
    /// as nobody ever dismisses it, and its address and the token of its link are of no use any more.
    /// A notice that does not come by mail, was tried by it already, or is gone, is left as it is.
    /// A notice for an account whose address the notifications have not heard of yet is refused,
    /// so it is offered again once the address may have come; a deleted account's notices are gone.
    /// The mail is claimed in a transaction of its own before it is sent, so of two senders
    /// only one sends it. If the sender stops between the claim and the record, the claim is kept
    /// until `record_claims_held_too_long` records the mail as not delivered.
    pub async fn deliver_by_mail(
        &self,
        notice: &NoticeId,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let key = AggregateId::from(notice);
        let Some(standing) = self.notice_events.latest_if_any(None, &key).await? else {
            return Ok(None);
        };
        if !standing.state.awaits_delivery(Channel::Mail) {
            return Ok(None);
        }
        let about = standing.state.about();
        if self.is_about_what_is_gone(None, about).await? {
            return Ok(None);
        }
        let (to, language) = match standing.state.recipient() {
            Recipient::Account(account) => (
                self.known_address_of(account).await?,
                self.accounts
                    .languages
                    .language_of(None, account)
                    .await?
                    .unwrap_or_default(),
            ),
            Recipient::Address { email, language } => (email.clone(), *language),
        };
        let names = self.names_about(&[about]).await?;
        if !self.claim_mail_of(notice).await? {
            return Ok(None);
        }
        let delivered = self
            .send_mail(&to, &standing.state, &names, language, self.clock.now())
            .await;

        self.record_mail(notice, &standing.state, delivered).await
    }

    /// Records the mails claimed longer than `CLAIMS_HELD_AT_MOST` ago as not delivered,
    /// no more than asked, each in a transaction of its own.
    /// Their sender stopped between the claim and the record, so the mail did not go out.
    /// They are then told and forgotten as a mail that failed would be.
    /// It answers how many claims it took up.
    pub async fn record_claims_held_too_long(
        &self,
        at_most: usize,
    ) -> Result<usize, NotificationsError> {
        let held = self
            .catalog
            .claimed_before(self.clock.now() - CLAIMS_HELD_AT_MOST, at_most)
            .await?;
        for (notice, channel) in &held {
            let standing = self
                .notice_events
                .latest_if_any(None, &AggregateId::from(notice))
                .await?;
            match (channel, standing) {
                (Channel::Mail, Some(standing)) => {
                    self.record_mail(notice, &standing.state, false).await?;
                }
                _ => transactions::retrying!(&*self.transactions, |transaction| {
                    self.catalog
                        .forget_claim(transaction, notice, *channel)
                        .await?;

                    Ok::<_, NotificationsError>(())
                })?,
            }
        }

        Ok(held.len())
    }

    /// Records whether the notice's mail went out, and forgets its claim, in one transaction.
    /// A notice for a bare address is then forgotten.
    /// Where it did not go out, whoever's doing the notice tells of is told instead.
    /// A sender taken for stopped that records after all finds a bare address's notice forgotten,
    /// so it records nothing and tells nobody. An account's notice keeps its first record.
    async fn record_mail(
        &self,
        notice: &NoticeId,
        state: &Notice,
        delivered: bool,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let key = AggregateId::from(notice);
        let told_instead = if delivered {
            None
        } else {
            crate::notifications::told_instead(state.recipient(), state.about())
        };

        transactions::retrying!(&*self.transactions, |transaction| {
            self.catalog
                .forget_claim(transaction, notice, Channel::Mail)
                .await?;
            match self
                .notice_events
                .execute(
                    transaction,
                    &key,
                    NoticeCommand::RecordDelivery {
                        channel: Channel::Mail,
                        delivered,
                    },
                    &Agent::System,
                )
                .await
            {
                Ok(_) => {}
                Err(ServiceError::NotFound { .. }) => return Ok(None),
                Err(failure) => return Err(NotificationsError::from(failure)),
            }
            if let Recipient::Address { .. } = state.recipient() {
                self.forget_notice(transaction, notice, self.clock.now())
                    .await?;
            }

            match told_instead.clone() {
                Some((by, not_delivered)) => {
                    self.note(
                        Some(&mut *transaction),
                        Recipient::Account(by),
                        not_delivered,
                    )
                    .await
                }
                None => Ok(None),
            }
        })
    }

    /// Claims the notice's mail for this sender, and answers whether it got the claim.
    /// A notice whose mail another sender claimed or tried already is not claimed again.
    /// The claim is listed with its time, so one never recorded is found.
    async fn claim_mail_of(&self, notice: &NoticeId) -> Result<bool, NotificationsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let claimed = self
                .notice_events
                .execute(
                    transaction,
                    &AggregateId::from(notice),
                    NoticeCommand::ClaimDelivery {
                        channel: Channel::Mail,
                    },
                    &Agent::System,
                )
                .await?;
            if claimed.events.is_empty() {
                return Ok(false);
            }
            self.catalog
                .remember_claim(transaction, notice, Channel::Mail, self.clock.now())
                .await?;

            Ok(true)
        })
    }

    /// Forgets a notice completely: its events, the messages it published that are out already,
    /// and its row in the list, where a tombstone keeps a change heard late from bringing it back.
    /// Whether a notice is about a subject that is gone, or for a guest who asked to be forgotten.
    /// Its forgetting may have been heard before the notice was noted or listed,
    /// so the notice is not noted, mailed or listed any more, as it would lead to what is not there.
    async fn is_about_what_is_gone(
        &self,
        mut within: Option<&mut Transaction>,
        about: &About,
    ) -> Result<bool, NotificationsError> {
        let gone = [
            about.subject().map(Gone::Subject),
            about.guest().cloned().map(Gone::Guest),
        ];
        for gone in gone.iter().flatten() {
            if self
                .catalog
                .has_tombstone_of(within.as_deref_mut(), gone)
                .await?
            {
                return Ok(true);
            }
        }

        Ok(false)
    }

    async fn forget_notice(
        &self,
        transaction: &mut Transaction,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), NotificationsError> {
        let key = AggregateId::from(notice);
        self.notice_store
            .forget(transaction, &key, KIND)
            .await
            .map_err(ServiceError::<NoticeError>::Store)?;
        self.catalog.forget(transaction, notice, at).await?;

        Ok(())
    }

    /// Tells whoever's doing the notice tells of that it was not delivered to the account's address;
    /// nobody where nobody's doing it is, or the address is not known.
    /// Whether whoever a notice is for blocks its project from inviting them:
    /// an account by its own block or by its address's, a bare address by its digest.
    async fn is_blocked_from_inviting(
        &self,
        transaction: &mut Transaction,
        recipient: &Recipient,
        about: &About,
    ) -> Result<bool, NotificationsError> {
        let address = match recipient {
            Recipient::Account(account) => {
                let Some(block) = about.blocked_as(BlockedBy::Account(account.clone())) else {
                    return Ok(false);
                };
                if self
                    .blocks
                    .is_blocked(Some(&mut *transaction), &block)
                    .await?
                {
                    return Ok(true);
                }
                let Some(address) = self.address_of(Some(&mut *transaction), account).await? else {
                    return Ok(false);
                };
                address
            }
            Recipient::Address { email, .. } => email.clone(),
        };
        let digest = AddressDigest::of(&address, &self.address_key);
        let Some(block) = about.blocked_as(BlockedBy::Address(digest)) else {
            return Ok(false);
        };

        Ok(self
            .blocks
            .is_blocked(Some(&mut *transaction), &block)
            .await?)
    }

    async fn not_delivered_instead(
        &self,
        transaction: &mut Transaction,
        recipient: &Recipient,
        about: About,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let Some(by) = about.by().cloned() else {
            return Ok(None);
        };
        let to = match recipient {
            Recipient::Account(account) => {
                if about.is_for_an_account_picked() {
                    Some(Undelivered::Account(account.clone()))
                } else {
                    self.address_of(Some(&mut *transaction), account)
                        .await?
                        .map(Undelivered::Address)
                }
            }
            Recipient::Address { email, .. } => Some(Undelivered::Address(email.clone())),
        };
        let Some(to) = to else {
            return Ok(None);
        };

        self.note(
            Some(transaction),
            Recipient::Account(by),
            About::not_delivered(to, about),
        )
        .await
    }

    /// The account's address, refused while the notifications have not heard of it yet.
    async fn known_address_of(
        &self,
        account: &AccountId,
    ) -> Result<EmailAddress, NotificationsError> {
        self.address_of(None, account)
            .await?
            .ok_or(NotificationsError::AddressNotKnownYet)
    }

    async fn address_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, NotificationsError> {
        Ok(self.accounts.people.address_of(within, account).await?)
    }

    /// The account remembered with an address, if there is one, read in the transaction it is heard of in.
    pub async fn account_at(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, NotificationsError> {
        Ok(self
            .accounts
            .people
            .account_at(Some(transaction), email)
            .await?)
    }

    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
    ) -> Result<(), NotificationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .kept
                .remember_name(transaction, &person.account, &person.name)
                .await?;
            self.accounts
                .kept
                .remember_address(transaction, &person.account, &person.email)
                .await?;

            Ok(())
        })
    }

    /// The language an account speaks, if it is known, read in the transaction it is heard of in.
    pub async fn language_of(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<Option<Language>, NotificationsError> {
        Ok(self
            .accounts
            .languages
            .language_of(Some(&mut *transaction), account)
            .await?)
    }

    /// Remembers the language an account speaks, so its mails go out in it.
    pub async fn remember_language(
        &self,
        within: Option<&mut Transaction>,
        spoken: &SpokenLanguage,
    ) -> Result<(), NotificationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.accounts
                .kept
                .remember_language(
                    transaction,
                    &spoken.account,
                    spoken.language,
                    spoken.version,
                )
                .await?;

            Ok(())
        })
    }

    pub async fn forget_due(&self, at_most: usize) -> Result<usize, NotificationsError> {
        let now = self.clock.now();
        let due = self
            .catalog
            .due_for_forgetting(
                now - DISMISSED_KEPT_FOR,
                now - UNDISMISSED_KEPT_FOR,
                at_most,
            )
            .await?;
        for notice in &due {
            transactions::retrying!(&*self.transactions, |transaction| {
                self.forget_notice(transaction, notice, now).await?;

                Ok::<_, NotificationsError>(())
            })?;
        }

        Ok(due.len())
    }

    /// Forgets every notice of a deleted account completely, the same way an old notice is forgotten.
    /// Also forgets the account's name.
    pub async fn forget_account(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), NotificationsError> {
        let now = self.clock.now();

        transactions::joining!(&*self.transactions, within, |transaction| {
            let notices = self.catalog.notices_of(transaction, account).await?;
            for notice in &notices {
                self.forget_notice(transaction, notice, now).await?;
            }
            self.accounts.kept.forget(transaction, account, now).await?;
            self.settings_store
                .forget(
                    transaction,
                    &AggregateId::from(account.to_string()),
                    SETTINGS_KIND,
                )
                .await
                .map_err(ServiceError::<SettingsError>::Store)?;

            Ok(())
        })
    }

    /// Forgets every notice about a subject that is gone completely, the same way an old notice is forgotten,
    /// so no notice leads to what is not there any more.
    pub async fn forget_notices_about(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<(), NotificationsError> {
        let now = self.clock.now();

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_tombstone_of(transaction, &Gone::Subject(subject.clone()), now)
                .await?;
            let notices = self.catalog.notices_about(transaction, subject).await?;
            for notice in &notices {
                self.forget_notice(transaction, notice, now).await?;
            }

            Ok(())
        })
    }

    /// Forgets every notice for or about a guest without an account who asked to be forgotten,
    /// the same way an old notice is forgotten, with what it published.
    pub async fn forget_guest(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestLink,
    ) -> Result<(), NotificationsError> {
        let now = self.clock.now();

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_tombstone_of(transaction, &Gone::Guest(guest.clone()), now)
                .await?;
            let notices = self.catalog.notices_of_guest(transaction, guest).await?;
            for notice in &notices {
                self.forget_notice(transaction, notice, now).await?;
            }

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, NotificationsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            Ok(self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?)
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        notice: &NoticeId,
    ) -> Result<(), NotificationsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let Some(standing) = self
                .notice_events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(notice))
                .await?
            else {
                return Ok(());
            };
            if self
                .is_about_what_is_gone(Some(&mut *transaction), standing.state.about())
                .await?
            {
                return self
                    .forget_notice(transaction, notice, self.clock.now())
                    .await;
            }
            self.catalog
                .remember(
                    transaction,
                    &NoticeSummary::of(*notice, standing.version, &standing.state),
                )
                .await?;

            Ok(())
        })
    }

    /// The ids of every notice recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn notice_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<NoticeId>, NotificationsError> {
        let after: Option<NoticeId> = after.map(str::parse).transpose()?;
        let after = after.as_ref().map(AggregateId::from);

        self.notice_events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every notice listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<NoticeId>, NotificationsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many notices are listed, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, NotificationsError> {
        Ok(self.catalog.count().await?)
    }

    /// Lists a notice again from its stream, for a rebuild.
    /// A notice whose stream is gone is forgotten.
    pub async fn recatalogue(&self, notice: &str) -> Result<(), NotificationsError> {
        let id: NoticeId = notice.parse()?;
        let recorded = self
            .notice_events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, NotificationsError>(())
        })
    }
}

impl NotificationsCore {
    /// How the agent hears of each kind of notice: as chosen, or as every account starts.
    /// Only an account has settings.
    pub async fn settings_of(
        &self,
        agent: &Agent,
    ) -> Result<NotificationSettings, NotificationsError> {
        self.settings_for(None, &account_of(agent)?).await
    }

    async fn settings_for(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<NotificationSettings, NotificationsError> {
        let key = AggregateId::from(account.to_string());

        Ok(self
            .settings_events
            .latest_if_any(within, &key)
            .await?
            .map_or_else(NotificationSettings::starting, |standing| standing.state))
    }

    /// Keeps the channels a kind of notice reaches the agent by from now on; none tells it no more.
    pub async fn choose_channels(
        &self,
        kind: NoticeKind,
        channels: Channels,
        agent: &Agent,
    ) -> Result<(), NotificationsError> {
        let key = AggregateId::from(account_of(agent)?.to_string());

        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(None),
            |transaction| {
                let choosing = SettingsCommand::Choose {
                    kind,
                    channels: channels.clone(),
                };
                if self
                    .settings_events
                    .execute_if_any(transaction, &key, choosing.clone(), agent)
                    .await?
                    .is_none()
                {
                    self.settings_events
                        .begin(transaction, &key, choosing, agent)
                        .await?;
                }

                Ok(())
            }
        )
    }
}

impl NotificationsCore {
    /// The token for the address's unsubscribe link, for whoever a notice is for.
    /// There is none where they stopped mail from the instance, as they get no mail:
    /// an account by its own block or by its address's, a bare address by its digest.
    pub(crate) async fn unsubscribe_token_for(
        &self,
        recipient: &Recipient,
        address: &EmailAddress,
    ) -> Result<Option<UnsubscribeToken>, NotificationsError> {
        let no_mail = |by| Block {
            by,
            subject: BlockedSubject::Instance,
            from: BlockedFrom::Mailing,
        };
        if let Recipient::Account(account) = recipient
            && self
                .blocks
                .is_blocked(None, &no_mail(BlockedBy::Account(account.clone())))
                .await?
        {
            return Ok(None);
        }
        let digest = AddressDigest::of(address, &self.address_key);
        if self
            .blocks
            .is_blocked(None, &no_mail(BlockedBy::Address(digest)))
            .await?
        {
            return Ok(None);
        }

        Ok(Some(UnsubscribeToken::for_address(
            address,
            &self.address_key,
        )))
    }
}

/// The account acting, whose settings are named by its id.
fn account_of(agent: &Agent) -> Result<AccountId, NotificationsError> {
    match agent {
        Agent::Account(account) => Ok(account.clone()),
        _ => Err(NotificationsError::Settings(ServiceError::NotFound {
            aggregate: AggregateId::from(String::new()),
            kind: SETTINGS_KIND,
        })),
    }
}

/// Who is told instead when a notice for a bare address could not be delivered, and what they are told:
/// the account whose doing the notice tells of learns that it did not reach the address,
/// where the notice lets it learn so.
fn told_instead(recipient: &Recipient, about: &About) -> Option<(AccountId, About)> {
    let Recipient::Address { email, .. } = recipient else {
        return None;
    };
    if !about.undelivered_is_told() {
        return None;
    }

    Some((
        about.by()?.clone(),
        About::not_delivered(Undelivered::Address(email.clone()), about.clone()),
    ))
}

fn not_found(notice: &NoticeId) -> NotificationsError {
    NotificationsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(notice),
        kind: KIND,
    })
}

impl KeepsProjects for NotificationsCore {
    type Refused = NotificationsError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

impl KeepsBlocks for NotificationsCore {
    type Refused = NotificationsError;

    fn blocks(&self) -> &dyn KnownBlocks {
        &*self.blocks
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}
