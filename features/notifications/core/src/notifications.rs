use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::slice;
use std::sync::Arc;

use clock::Clock;
use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing,
    Version,
};
use speech::Language;
use time::{Duration, OffsetDateTime};
use transacting::{Transaction, Transactions};

use email::{AddressDigest, AddressKey};

use crate::address_key::UnsubscribeToken;
use crate::catalog::{NoticeCatalog, NoticeSummary, Person, ProjectName, SpokenLanguage};
use crate::error::NotificationsError;
use crate::id::NoticeId;
use crate::kept_blocks::{Block, BlockLink, BlockedBy, KeptBlocks};
use crate::mailing::NoticeMailing;
use crate::notice::{
    About, KIND, Notice, NoticeCommand, NoticeError, NoticeEvent, ProjectLink, Recipient, Subject,
};
use crate::settings::{
    Channel, Channels, NoticeKind, NotificationSettings, SETTINGS_KIND, SettingsCommand,
    SettingsError, SettingsEvent,
};
use crate::unsubscription::{
    UNSUBSCRIPTION_KIND, Unsubscription, UnsubscriptionCommand, UnsubscriptionEvent,
};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    pub people: HashMap<AccountId, String>,
    pub projects: HashMap<ProjectLink, String>,
}

pub const DISMISSED_KEPT_FOR: Duration = Duration::days(30);
pub const RESUBSCRIBED_KEPT_FOR: Duration = Duration::days(90);
pub const UNDISMISSED_KEPT_FOR: Duration = Duration::days(90);

#[derive(Clone)]
pub struct NotificationsCore {
    notice_store: Arc<dyn EventStore<NoticeEvent>>,
    settings_store: Arc<dyn EventStore<SettingsEvent>>,
    transactions: Arc<dyn Transactions>,
    notice_events: Arc<EventSourcingService<Notice>>,
    settings_events: Arc<EventSourcingService<NotificationSettings>>,
    unsubscription_store: Arc<dyn EventStore<UnsubscriptionEvent>>,
    unsubscription_events: Arc<EventSourcingService<Unsubscription>>,
    address_key: AddressKey,
    catalog: Arc<dyn NoticeCatalog>,
    kept_blocks: Arc<dyn KeptBlocks>,
    clock: Arc<dyn Clock>,
    pub(crate) mailing: Option<NoticeMailing>,
}

impl NotificationsCore {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        notice_store: Arc<dyn EventStore<NoticeEvent>>,
        settings_store: Arc<dyn EventStore<SettingsEvent>>,
        unsubscription_store: Arc<dyn EventStore<UnsubscriptionEvent>>,
        transactions: Arc<dyn Transactions>,
        catalog: Arc<dyn NoticeCatalog>,
        kept_blocks: Arc<dyn KeptBlocks>,
        clock: Arc<dyn Clock>,
        address_key: AddressKey,
    ) -> Self {
        Self {
            unsubscription_events: Arc::new(EventSourcingService::new(
                unsubscription_store.clone(),
                clock.clone(),
            )),
            unsubscription_store,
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
            kept_blocks,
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
        if self.is_blocked_from_inviting(&recipient, &about).await? {
            return Box::pin(self.not_delivered_instead(within, &recipient, about)).await;
        }
        let channels = match (&recipient, about.kind()) {
            (Recipient::Account(account), Some(kind)) => {
                self.settings_for(account).await?.channels_for(kind)
            }
            (Recipient::Account(_), None) => Channels::from([Channel::Bell]),
            (Recipient::Address { .. }, _) => Channels::from([Channel::Mail]),
        };
        if channels.is_empty() {
            return Ok(None);
        }
        if let Some(project) = about.project()
            && self.catalog.has_project_tombstone(project).await?
        {
            return Ok(None);
        }
        let id = NoticeId::generate(self.clock.now());

        transacting::joining!(&*self.transactions, within, |transaction| {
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
        let standing = self.notice_events.latest(&AggregateId::from(&id)).await?;
        if !standing.state.is_for(agent) {
            return Err(not_found(&id));
        }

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
        transacting::retrying!(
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

    /// The agent's notices that reach it by a channel and are not dismissed, newest first.
    pub async fn open_for(
        &self,
        agent: &Agent,
        channel: Channel,
    ) -> Result<Vec<NoticeSummary>, NotificationsError> {
        match agent {
            Agent::Account(account) => Ok(self.catalog.open_for(account, channel).await?),
            _ => Ok(Vec::new()),
        }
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

        Ok(Names {
            people: self
                .catalog
                .people(&accounts)
                .await?
                .into_iter()
                .map(|person| (person.account, person.name))
                .collect(),
            projects: self
                .catalog
                .project_names(&projects)
                .await?
                .into_iter()
                .map(|named| (named.project, named.name))
                .collect(),
        })
    }

    /// Mails a notice that awaits going out by mail, and records whether it went out.
    /// When a notice for a bare address does not go out, the account whose doing it tells of
    /// is told so by the bell, in the same transaction. The answer is that notice, if one is noted.
    /// A notice that does not come by mail, was tried by it already, or is gone, is left as it is.
    pub async fn deliver_by_mail(
        &self,
        within: Option<&mut Transaction>,
        notice: &NoticeId,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let key = AggregateId::from(notice);
        let standing = match self.notice_events.latest(&key).await {
            Ok(standing) => standing,
            Err(ServiceError::NotFound { .. }) => return Ok(None),
            Err(failure) => return Err(failure.into()),
        };
        if !standing.state.awaits_delivery(Channel::Mail) {
            return Ok(None);
        }
        let about = standing.state.about();
        let (to, language) = match standing.state.recipient() {
            Recipient::Account(account) => (
                self.address_of(account).await?,
                self.catalog.language_of(account).await?.unwrap_or_default(),
            ),
            Recipient::Address { email, language } => (Some(email.clone()), *language),
        };
        let names = self.names_about(&[about]).await?;
        let delivered = self
            .send_mail(
                to.as_ref(),
                &standing.state,
                &names,
                language,
                self.clock.now(),
            )
            .await;
        let told_instead = if delivered {
            None
        } else {
            crate::notifications::told_instead(standing.state.recipient(), about)
        };

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.notice_events
                .execute(
                    transaction,
                    &key,
                    NoticeCommand::RecordDelivery {
                        channel: Channel::Mail,
                        delivered,
                    },
                    &Agent::System,
                )
                .await?;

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

    /// Tells whoever's doing the notice tells of that it was not delivered to the account's address;
    /// nobody where nobody's doing it is, or the address is not known.
    /// Whether whoever a notice is for blocks its project from inviting them:
    /// an account by its own block or by its address's, a bare address by its digest.
    async fn is_blocked_from_inviting(
        &self,
        recipient: &Recipient,
        about: &About,
    ) -> Result<bool, NotificationsError> {
        let address = match recipient {
            Recipient::Account(account) => {
                let Some(block) = about.blocked_as(BlockedBy::Account(account.clone())) else {
                    return Ok(false);
                };
                if self.kept_blocks.is_blocked(&block).await? {
                    return Ok(true);
                }
                let Some(address) = self.address_of(account).await? else {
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

        Ok(self.kept_blocks.is_blocked(&block).await?)
    }

    async fn not_delivered_instead(
        &self,
        within: Option<&mut Transaction>,
        recipient: &Recipient,
        about: About,
    ) -> Result<Option<NoticeId>, NotificationsError> {
        let Some(by) = about.by().cloned() else {
            return Ok(None);
        };
        let to = match recipient {
            Recipient::Account(account) => self.address_of(account).await?,
            Recipient::Address { email, .. } => Some(email.clone()),
        };
        let Some(to) = to else {
            return Ok(None);
        };

        self.note(
            within,
            Recipient::Account(by),
            About::NotDelivered {
                to,
                about: Box::new(about),
            },
        )
        .await
    }

    async fn address_of(
        &self,
        account: &AccountId,
    ) -> Result<Option<EmailAddress>, NotificationsError> {
        Ok(self
            .catalog
            .people(slice::from_ref(account))
            .await?
            .into_iter()
            .next()
            .map(|person| person.email))
    }

    /// The account remembered with an address, if there is one.
    pub async fn account_at(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, NotificationsError> {
        Ok(self.catalog.account_at(email).await?)
    }

    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog.remember_person(transaction, person).await?;

            Ok(())
        })
    }

    /// The language an account speaks, if it is known.
    pub async fn language_of(
        &self,
        account: &AccountId,
    ) -> Result<Option<Language>, NotificationsError> {
        Ok(self.catalog.language_of(account).await?)
    }

    /// Remembers the language an account speaks, so its mails go out in it.
    pub async fn remember_language(
        &self,
        within: Option<&mut Transaction>,
        spoken: &SpokenLanguage,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog.remember_language(transaction, spoken).await?;

            Ok(())
        })
    }

    pub async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        named: &ProjectName,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project_name(transaction, named)
                .await?;

            Ok(())
        })
    }

    pub async fn lay_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_project_tombstone(transaction, project, at)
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
            transacting::retrying!(&*self.transactions, |transaction| {
                self.notice_store
                    .forget(transaction, &AggregateId::from(notice), KIND)
                    .await
                    .map_err(ServiceError::<NoticeError>::Store)?;
                self.catalog.forget(transaction, notice, now).await?;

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
        let notices = self.catalog.notices_of(account).await?;
        let now = self.clock.now();

        transacting::joining!(&*self.transactions, within, |transaction| {
            for notice in &notices {
                self.notice_store
                    .forget(transaction, &AggregateId::from(notice), KIND)
                    .await
                    .map_err(ServiceError::<NoticeError>::Store)?;
                self.catalog.forget(transaction, notice, now).await?;
            }
            self.catalog.forget_person(transaction, account).await?;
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
        let notices = self.catalog.notices_about(subject).await?;
        let now = self.clock.now();

        transacting::joining!(&*self.transactions, within, |transaction| {
            for notice in &notices {
                self.notice_store
                    .forget(transaction, &AggregateId::from(notice), KIND)
                    .await
                    .map_err(ServiceError::<NoticeError>::Store)?;
                self.catalog.forget(transaction, notice, now).await?;
            }

            Ok(())
        })
    }

    /// Keeps a block as made, as of its version, unless it was forgotten.
    pub async fn remember_blocked(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks
                .remember_blocked(transaction, id, block, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps a block as lifted, as of its version, unless it was forgotten.
    pub async fn remember_lifted(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks
                .remember_lifted(transaction, id, version)
                .await?;

            Ok(())
        })
    }

    /// Lets go of a block forgotten, so that nothing heard of it later keeps it again.
    pub async fn forget_block(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), NotificationsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.kept_blocks.forget(transaction, id, at).await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, NotificationsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let projects = self
                .catalog
                .forget_project_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let notices = self
                .catalog
                .forget_notice_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let blocks = self
                .kept_blocks
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(projects + notices + blocks)
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        notice: &NoticeId,
    ) -> Result<(), NotificationsError> {
        let standing = match self.notice_events.latest(&AggregateId::from(notice)).await {
            Ok(standing) => standing,
            Err(ServiceError::NotFound { .. }) => return Ok(()),
            Err(failure) => return Err(failure.into()),
        };

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember(
                    transaction,
                    &NoticeSummary::of(*notice, standing.version, &standing.state),
                )
                .await?;

            Ok(())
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
        self.settings_for(&account_of(agent)?).await
    }

    async fn settings_for(
        &self,
        account: &AccountId,
    ) -> Result<NotificationSettings, NotificationsError> {
        let key = AggregateId::from(account.to_string());

        match self.settings_events.latest(&key).await {
            Ok(standing) => Ok(standing.state),
            Err(ServiceError::NotFound { .. }) => Ok(NotificationSettings::starting()),
            Err(failure) => Err(failure.into()),
        }
    }

    /// Keeps the channels a kind of notice reaches the agent by from now on; none tells it no more.
    pub async fn choose_channels(
        &self,
        kind: NoticeKind,
        channels: Channels,
        agent: &Agent,
    ) -> Result<(), NotificationsError> {
        let key = AggregateId::from(account_of(agent)?.to_string());

        transacting::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(None),
            |transaction| {
                let choosing = SettingsCommand::Choose {
                    kind,
                    channels: channels.clone(),
                };
                match self
                    .settings_events
                    .execute(transaction, &key, choosing.clone(), agent)
                    .await
                {
                    Err(ServiceError::NotFound { .. }) => {
                        self.settings_events
                            .begin(transaction, &key, choosing, agent)
                            .await?;
                    }
                    chosen => {
                        chosen?;
                    }
                }

                Ok(())
            }
        )
    }
}

impl NotificationsCore {
    /// Stops mail to the address the token was made for.
    pub async fn unsubscribe(&self, token: &UnsubscribeToken) -> Result<(), NotificationsError> {
        self.change_unsubscription(token, UnsubscriptionCommand::Unsubscribe)
            .await
    }

    /// Restarts mail to the address the token was made for.
    pub async fn resubscribe(&self, token: &UnsubscribeToken) -> Result<(), NotificationsError> {
        self.change_unsubscription(token, UnsubscriptionCommand::Resubscribe)
            .await
    }

    /// Whether the address unsubscribed from mail.
    pub async fn is_unsubscribed(
        &self,
        address: &EmailAddress,
    ) -> Result<bool, NotificationsError> {
        self.is_unsubscribed_under(address, &self.address_key).await
    }

    /// The token for the address's unsubscribe link.
    /// There is none where the address unsubscribed, as it gets no mail.
    pub(crate) async fn unsubscribe_token_for(
        &self,
        address: &EmailAddress,
    ) -> Result<Option<UnsubscribeToken>, NotificationsError> {
        if self
            .is_unsubscribed_under(address, &self.address_key)
            .await?
        {
            return Ok(None);
        }

        Ok(Some(UnsubscribeToken::for_address(
            address,
            &self.address_key,
        )))
    }

    /// Forgets the unsubscriptions of addresses that resubscribed 90 days ago or longer.
    /// Returns how many it forgot.
    pub async fn forget_old_unsubscriptions(
        &self,
        at_most: usize,
    ) -> Result<usize, NotificationsError> {
        let due = self
            .catalog
            .resubscribed_before(self.clock.now() - RESUBSCRIBED_KEPT_FOR, at_most)
            .await?;
        for address in &due {
            let key = AggregateId::from(address.as_str().to_owned());
            transacting::retrying!(&*self.transactions, |transaction| {
                let still_unsubscribed = match self
                    .unsubscription_events
                    .latest_within(transaction, &key)
                    .await
                {
                    Ok(standing) => standing.state.is_unsubscribed(),
                    Err(ServiceError::NotFound { .. }) => false,
                    Err(failure) => return Err(failure.into()),
                };
                if !still_unsubscribed {
                    self.unsubscription_store
                        .forget(transaction, &key, UNSUBSCRIPTION_KIND)
                        .await
                        .map_err(ServiceError::<Infallible>::Store)?;
                }
                self.catalog
                    .forget_resubscribed(transaction, address)
                    .await?;

                Ok::<_, NotificationsError>(())
            })?;
        }

        Ok(due.len())
    }

    async fn is_unsubscribed_under(
        &self,
        address: &EmailAddress,
        key: &AddressKey,
    ) -> Result<bool, NotificationsError> {
        let digest = AddressDigest::of(address, key);
        match self
            .unsubscription_events
            .latest(&AggregateId::from(digest.as_str().to_owned()))
            .await
        {
            Ok(standing) => Ok(standing.state.is_unsubscribed()),
            Err(ServiceError::NotFound { .. }) => Ok(false),
            Err(failure) => Err(failure.into()),
        }
    }

    async fn change_unsubscription(
        &self,
        token: &UnsubscribeToken,
        command: UnsubscriptionCommand,
    ) -> Result<(), NotificationsError> {
        let digest = token
            .digest(&self.address_key)
            .ok_or(NotificationsError::UnknownLink)?;
        let key = AggregateId::from(digest.as_str().to_owned());

        transacting::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(None),
            |transaction| {
                match self
                    .unsubscription_events
                    .execute(transaction, &key, command, &Agent::System)
                    .await
                {
                    Err(ServiceError::NotFound { .. }) => {
                        self.unsubscription_events
                            .begin(transaction, &key, command, &Agent::System)
                            .await?;
                    }
                    changed => {
                        changed?;
                        match command {
                            UnsubscriptionCommand::Unsubscribe => {
                                self.catalog
                                    .forget_resubscribed(transaction, &digest)
                                    .await?;
                            }
                            UnsubscriptionCommand::Resubscribe => {
                                self.catalog
                                    .remember_resubscribed(transaction, &digest, self.clock.now())
                                    .await?;
                            }
                        }
                    }
                }

                Ok(())
            }
        )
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
        About::NotDelivered {
            to: email.clone(),
            about: Box::new(about.clone()),
        },
    ))
}

fn not_found(notice: &NoticeId) -> NotificationsError {
    NotificationsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(notice),
        kind: KIND,
    })
}
