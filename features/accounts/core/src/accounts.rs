mod codes;
mod deleting;
mod invitations;
mod keys;
mod languages;
mod operating;
mod passkeys;
mod pictures;
mod profiles;
mod second_step;
mod sessions;
mod sign_ups;
mod totp;

use std::sync::Arc;

use clock::Clock;
use eventsourcing::{Agent, AggregateId, EventSourcingService, EventStore, Standing, Version};
use limits::{Admission, RateLimit, RateLimiter, Throttles};
use mailing::Mailer;
use projects_support::{KnownProjects, ProjectTrash};
use time::Duration;
use tokio::sync::watch;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};
use trash_keeping::Trash;

use crate::account::{Account, AccountCommand, AccountEvent};
use crate::catalog::{AccountCatalog, AccountSummary};
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::key_ceremonies::KeyCeremonies;
use crate::password::PasswordHash;
use crate::secrets::{
    EmailAddresses, InvitationTickets, KeyCeremoniesUnderWay, KeyCredentials, Operators, Passwords,
    SecondFactors, SecretStores, SecretsError, Sessions, Verifications,
};
use crate::signing_up::SigningUp;
use crate::throttle::{AccountTries, Guarded};
use crate::totp_key::TotpKey;
use email::EmailAddress;

pub use keys::AddedKey;
pub use operating::WaysIn;
pub use profiles::Profile;
pub use sessions::{SESSIONS_OWING_PER_ACCOUNT, SESSIONS_PER_ACCOUNT, SignedIn};
pub use totp::SettingUpTotp;

const CLAIM_ABANDONED_AFTER: Duration = Duration::minutes(5);

const MAILING_ANYONE: &str = "mailing-anyone";

/// How many mails anyone may make the instance send, unless the instance is told otherwise.
pub const MAILING_ALLOWED: RateLimit = RateLimit::hourly(100);

/// What accounts keeps of its own: its events, the secrets beside them, its list,
/// and the trash deleted accounts wait in, and the transactions they are written in.
pub struct AccountStores {
    pub store: Arc<dyn EventStore<AccountEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub secrets: SecretStores,
    pub catalog: Arc<dyn AccountCatalog>,
    pub trash: Arc<dyn Trash>,
    pub projects: ProjectParts,
    pub tombstones: Arc<dyn Tombstones>,
}

/// The kind of tombstone an account gone from the list leaves.
const ACCOUNT_TOMBSTONE: &str = "account";

/// What accounts keeps of the projects: how it is written, and whether a project is in the trash.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub trash: Arc<dyn ProjectTrash>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part accounts reads.
    pub fn of<T: KnownProjects + ProjectTrash + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            trash: store,
        }
    }
}

#[derive(Clone)]
pub struct AccountsCore {
    events: Arc<EventSourcingService<Account>>,
    transactions: Arc<dyn Transactions>,
    email_addresses: Arc<dyn EmailAddresses>,
    passwords: Arc<dyn Passwords>,
    verifications: Arc<dyn Verifications>,
    sessions: Arc<dyn Sessions>,
    throttles: Arc<dyn Throttles>,
    operators: Arc<dyn Operators>,
    invitation_tickets: Arc<dyn InvitationTickets>,
    second_factors: Arc<dyn SecondFactors>,
    totp_key: Option<TotpKey>,
    key_credentials: Arc<dyn KeyCredentials>,
    key_ceremonies: Option<KeyCeremonies>,
    ceremonies_under_way: Arc<dyn KeyCeremoniesUnderWay>,
    catalog: Arc<dyn AccountCatalog>,
    trash: Arc<dyn Trash>,
    projects: ProjectParts,
    tombstones: Arc<dyn Tombstones>,
    mailer: Arc<dyn Mailer>,
    clock: Arc<dyn Clock>,
    signing_up: SigningUp,
    mailing_anyone: RateLimiter,
    tries: AccountTries,
    sessions_checked: Arc<watch::Sender<u64>>,
}

impl AccountsCore {
    pub fn new(stores: AccountStores, mailer: Arc<dyn Mailer>, clock: Arc<dyn Clock>) -> Self {
        let AccountStores {
            store,
            transactions,
            secrets,
            catalog,
            trash,
            projects,
            tombstones,
        } = stores;

        let SecretStores {
            email_addresses,
            passwords,
            verifications,
            sessions,
            throttles,
            operators,
            invitation_tickets,
            second_factors,
            key_credentials,
            key_ceremonies: ceremonies_under_way,
        } = secrets;
        PasswordHash::ready_stand_in();

        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            transactions,
            email_addresses,
            passwords,
            verifications,
            sessions,
            mailing_anyone: RateLimiter::new(MAILING_ANYONE, MAILING_ALLOWED, throttles.clone()),
            throttles,
            operators,
            invitation_tickets,
            second_factors,
            key_credentials,
            totp_key: None,
            key_ceremonies: None,
            ceremonies_under_way,
            catalog,
            trash,
            projects,
            tombstones,
            mailer,
            clock,
            signing_up: SigningUp::Open,
            tries: crate::throttle::ACCOUNT_TRIES,
            sessions_checked: Arc::new(watch::Sender::new(0)),
        }
    }

    pub fn signing_up(self, signing_up: SigningUp) -> Self {
        Self { signing_up, ..self }
    }

    /// Limits the mails that anyone may make the instance send to the given rate limit,
    /// across the whole instance.
    /// This covers codes, notices that an address already has an account, and whatever counts its mail in `mail_limiter`.
    /// It stops anyone from using the instance to mail strangers in bulk.
    pub fn limiting_mail(self, allowed: RateLimit) -> Self {
        Self {
            mailing_anyone: self.mailing_anyone.allowing(allowed),
            ..self
        }
    }

    /// Lets in as many tries free at what accounts guards as told, before each further one waits.
    pub fn limiting_tries(self, tries: AccountTries) -> Self {
        Self { tries, ..self }
    }

    /// Another limiter kept in the throttles of accounts, counted under its own name.
    pub fn rate_limiter(&self, guarded: &'static str, limit: RateLimit) -> RateLimiter {
        RateLimiter::new(guarded, limit, self.throttles.clone())
    }

    /// The limiter of mail that anyone may make the instance send, counted across the whole instance.
    /// Whatever it is handed to counts its mail in it too.
    pub fn mail_limiter(&self) -> RateLimiter {
        self.mailing_anyone.clone()
    }

    /// The ids of every account recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn account_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<AccountId>, AccountsError> {
        let after: Option<AccountId> = after.map(str::parse).transpose()?;
        let after = after.as_ref().map(AggregateId::from);

        self.events
            .streams(after.as_ref(), at_most)
            .await?
            .iter()
            .map(|id| Ok(id.as_str().parse()?))
            .collect()
    }

    /// The ids of every account listed, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<AccountId>, AccountsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many accounts are listed, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, AccountsError> {
        Ok(self.catalog.count().await?)
    }

    /// Lists an account again from its stream, for a rebuild.
    /// An account whose stream is gone is forgotten.
    pub async fn recatalogue(&self, account: &str) -> Result<(), AccountsError> {
        let id: AccountId = account.parse()?;
        let recorded = self
            .events
            .latest_if_any(None, &AggregateId::from(&id))
            .await?
            .is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(transaction), &id).await?;
            } else {
                self.forget_listed(transaction, &id).await?;
            }

            Ok::<_, AccountsError>(())
        })
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        id: &AccountId,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self
                .events
                .latest(Some(&mut *transaction), &AggregateId::from(id))
                .await?;
            if standing.state.is_gone() {
                self.forget_listed(transaction, id).await?;
            } else if !self
                .tombstones
                .is_laid(Some(&mut *transaction), ACCOUNT_TOMBSTONE, &id.to_string())
                .await?
            {
                self.catalog
                    .remember(
                        transaction,
                        &AccountSummary::of(*id, standing.version, &standing.state),
                    )
                    .await?;
            }

            Ok(())
        })
    }

    /// Forgets an account gone from the list, and lays its tombstone,
    /// so a rebuild that read it before it was gone cannot list it again.
    async fn forget_listed(
        &self,
        transaction: &mut Transaction,
        id: &AccountId,
    ) -> Result<(), AccountsError> {
        self.tombstones
            .lay(
                transaction,
                ACCOUNT_TOMBSTONE,
                &id.to_string(),
                self.clock.now(),
            )
            .await?;
        self.catalog.forget(transaction, id).await?;

        Ok(())
    }

    pub(super) async fn carry_out_in(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        expected: Option<Version>,
        command: AccountCommand,
        agent: &Agent,
    ) -> Result<(), AccountsError> {
        self.events
            .execute_at(
                transaction,
                &AggregateId::from(account),
                expected,
                command,
                agent,
            )
            .await?;

        Ok(())
    }

    /// Refuses a try held back by its throttle, once tried too often; the try is counted.
    pub(super) async fn assert_admitted(
        &self,
        guarded: Guarded,
        who: &str,
    ) -> Result<(), AccountsError> {
        match self
            .throttles
            .admit(
                guarded.as_str(),
                who,
                self.tries.of(guarded),
                self.clock.now(),
            )
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(AccountsError::Throttled { wait }),
        }
    }

    /// Refuses a mail to the address once it or the whole instance was mailed too often; the mail is counted.
    pub(super) async fn assert_may_mail(&self, email: &EmailAddress) -> Result<(), AccountsError> {
        self.assert_admitted(Guarded::SendingCodes, email.as_str())
            .await?;
        match self.mailing_anyone.admit(self.clock.now()).await? {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(AccountsError::Throttled { wait }),
        }
    }

    pub(super) async fn claim_address(
        &self,
        transaction: &mut Transaction,
        email: &EmailAddress,
        id: &AccountId,
    ) -> Result<bool, AccountsError> {
        let now = self.clock.now();
        match self
            .email_addresses
            .claim(transaction, email, id, now)
            .await
        {
            Err(SecretsError::Taken) => {}
            claimed => {
                claimed?;
                return Ok(true);
            }
        }
        let Some(holder) = self
            .email_addresses
            .holder(Some(&mut *transaction), email)
            .await?
        else {
            return Ok(false);
        };

        if self
            .events
            .latest_if_any(Some(&mut *transaction), &AggregateId::from(&holder))
            .await?
            .is_some()
        {
            return Ok(false);
        }

        Ok(self
            .email_addresses
            .take_over(
                transaction,
                email,
                &holder,
                id,
                now - CLAIM_ABANDONED_AFTER,
                now,
            )
            .await?)
    }

    pub(super) async fn whose(
        &self,
        mut within: Option<&mut Transaction>,
        email: &EmailAddress,
    ) -> Result<Option<(AccountId, Account)>, AccountsError> {
        let Some(id) = self
            .email_addresses
            .holder(within.as_deref_mut(), email)
            .await?
        else {
            return Ok(None);
        };
        let Some(standing) = self
            .events
            .latest_if_any(within, &AggregateId::from(&id))
            .await?
        else {
            return Ok(None);
        };
        let account = standing.state;

        Ok((account.email() == email).then_some((id, account)))
    }

    pub(super) async fn get(
        &self,
        within: Option<&mut Transaction>,
        id: &AccountId,
    ) -> Result<Standing<Account>, AccountsError> {
        Ok(self.events.latest(within, &AggregateId::from(id)).await?)
    }

    pub(super) async fn get_if_any(
        &self,
        id: &AccountId,
    ) -> Result<Option<Standing<Account>>, AccountsError> {
        Ok(self
            .events
            .latest_if_any(None, &AggregateId::from(id))
            .await?)
    }
}
