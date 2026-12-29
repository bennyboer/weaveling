mod deleting;
mod guests;
mod heard;
mod in_use;
mod operating;
mod own_uploads;
mod reading;
pub(crate) mod uploading;

pub use in_use::ReadingCopyMade;

use std::sync::Arc;

use access::AccessAuthorizer;
use authorizing::{Act, Authorizer, Verdict};
use clock::Clock;
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing,
};
use guests_support::KnownGuestAccess;
use limits::{RateLimit, RateLimiter, Throttles};
use projects_support::{KnownProjects, ProjectNames};
use readings_support::{KeepsReadingCopies, KnownReadingCopies, ReadingCopyOpenings};
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::account_limits::AccountLimits;
use crate::asset::{Asset, AssetCommand, AssetEvent, KIND, Owner, ProjectLink};
use crate::catalog::AssetCatalog;
use crate::contents::Contents;
use crate::error::AssetsError;
use crate::id::AssetId;
use crate::images::Images;
use crate::limits::Limits;
use crate::uses::{AssetUses, Holder, ReadingCopyLink};

pub use deleting::SWEPT_AT_ONCE;
pub use own_uploads::OwnUsage;
pub use reading::Content;
pub use uploading::UPLOADING_ALLOWED;

/// What assets keeps of its own: its events, its list, the files' contents and the images made of them,
/// the tombstones it lays, and the transactions they are written in.
pub struct AssetStores {
    pub store: Arc<dyn EventStore<AssetEvent>>,
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn AssetCatalog>,
    pub contents: Arc<dyn Contents>,
    pub images: Arc<dyn Images>,
    /// Counts the images each account uploads or copies, so it waits once it added too many.
    pub throttles: Arc<dyn Throttles>,
}

/// What assets keeps from other features' messages: access, what uses each asset, the guests let in,
/// the names of projects, and until when each reading copy is open.
pub struct Remembered {
    pub access: AccessAuthorizer,
    pub uses: Arc<dyn AssetUses>,
    pub guest_access: Arc<dyn KnownGuestAccess>,
    pub projects: ProjectParts,
    pub reading_copies: ReadingCopyParts,
}

/// What assets keeps of the projects: how it is written, and the names it reads.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub names: Arc<dyn ProjectNames>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part assets reads.
    pub fn of<T: KnownProjects + ProjectNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What assets keeps of the reading copies: how it is written, and until when each is open.
#[derive(Clone)]
pub struct ReadingCopyParts {
    pub kept: Arc<dyn KnownReadingCopies>,
    pub openings: Arc<dyn ReadingCopyOpenings>,
}

impl ReadingCopyParts {
    /// One store of what is kept of the reading copies, handed over as each part assets reads.
    pub fn of<T: KnownReadingCopies + ReadingCopyOpenings + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            openings: store,
        }
    }
}

/// What decides who may do what with assets, and how much: the authorizer and the limits given to accounts.
pub struct Guards {
    pub authorizer: Arc<dyn Authorizer>,
    pub account_limits: Arc<dyn AccountLimits>,
}

/// The assets feature's only way in.
/// Its methods are grouped by job in the modules beside this one:
/// uploading, reading, deleting, operating, own uploads, what the feature heard, and what holds an asset in use.
#[derive(Clone)]
pub struct AssetsCore {
    events: Arc<EventSourcingService<Asset>>,
    tombstones: Arc<dyn Tombstones>,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn AssetCatalog>,
    access: AccessAuthorizer,
    account_limits: Arc<dyn AccountLimits>,
    contents: Arc<dyn Contents>,
    images: Arc<dyn Images>,
    authorizer: Arc<dyn Authorizer>,
    uses: Arc<dyn AssetUses>,
    guest_access: Arc<dyn KnownGuestAccess>,
    projects: ProjectParts,
    reading_copies: ReadingCopyParts,
    clock: Arc<dyn Clock>,
    limits: Limits,
    uploading: RateLimiter,
}

impl AssetsCore {
    pub fn new(
        stores: AssetStores,
        remembered: Remembered,
        guards: Guards,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let AssetStores {
            store,
            tombstones,
            transactions,
            catalog,
            contents,
            images,
            throttles,
        } = stores;
        let Remembered {
            access,
            uses,
            guest_access,
            projects,
            reading_copies,
        } = remembered;
        let Guards {
            authorizer,
            account_limits,
        } = guards;

        Self {
            events: Arc::new(EventSourcingService::new(store, clock.clone())),
            tombstones,
            transactions,
            catalog,
            access,
            account_limits,
            contents,
            images,
            authorizer,
            uses,
            guest_access,
            projects,
            reading_copies,
            clock,
            limits: Limits::default(),
            uploading: RateLimiter::new(
                crate::assets::uploading::UPLOADING,
                UPLOADING_ALLOWED,
                throttles,
            ),
        }
    }

    pub fn limited(self, limits: Limits) -> Self {
        Self { limits, ..self }
    }

    /// Limits how many assets one account may upload or copy in each stretch of time.
    pub fn limiting_uploading(self, allowed: RateLimit) -> Self {
        Self {
            uploading: self.uploading.allowing(allowed),
            ..self
        }
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Returns the limits an upload by the account must fit.
    /// If an operator gave the account its own limit, it replaces the default limit for accounts.
    /// This only applies if accounts have a limit at all.
    async fn limits_of(
        &self,
        transaction: &mut Transaction,
        uploader: Option<&AccountId>,
    ) -> Result<Limits, AssetsError> {
        let (Some(account), Some(_)) = (uploader, self.limits.each_account) else {
            return Ok(self.limits);
        };

        Ok(
            match self.account_limits.limit_of(transaction, account).await? {
                Some(own) => Limits {
                    each_account: Some(own),
                    ..self.limits
                },
                None => self.limits,
            },
        )
    }

    /// Records an asset as deleted by the agent, in the given transaction, and removes it from the catalog.
    /// Its stored pieces are left alone, since they can only be removed after the transaction has committed.
    async fn record_deleted(
        &self,
        transaction: &mut Transaction,
        id: &AssetId,
        agent: &Agent,
    ) -> Result<(), AssetsError> {
        self.events
            .execute_at(
                transaction,
                &AggregateId::from(id),
                None,
                AssetCommand::Delete,
                agent,
            )
            .await?;
        self.catalog.forget(transaction, id).await?;

        Ok(())
    }

    async fn standing(&self, id: &AssetId) -> Result<Standing<Asset>, AssetsError> {
        Ok(self.events.latest(None, &AggregateId::from(id)).await?)
    }

    /// Returns an asset as it stands, if it is not deleted and the agent may see it.
    /// Otherwise the asset is not found, so nobody learns of an asset they may not see.
    async fn seen_by(&self, id: &AssetId, agent: &Agent) -> Result<Standing<Asset>, AssetsError> {
        let standing = self.standing(id).await?;
        if standing.state.is_deleted() || !self.may_see(agent, id, standing.state.owner()).await? {
            return Err(not_found(id));
        }

        Ok(standing)
    }

    /// Whether the agent may see an asset.
    /// A guest may see an image a reading copy they were let in to shows, and nothing else.
    /// A project's asset may be seen by whoever may read the project, and by an account let in to a copy showing it.
    /// An account's asset may be seen by the account itself and by those who share a project with it.
    async fn may_see(
        &self,
        agent: &Agent,
        id: &AssetId,
        owner: &Owner,
    ) -> Result<bool, AssetsError> {
        match (owner, agent) {
            (_, Agent::Guest(_)) => self.shown_to_guest(agent, id, owner).await,
            (Owner::Project(project), _) => Ok(self
                .authorizer
                .may(None, agent, Act::Read, project.as_str())
                .await?
                || self.shown_to_guest(agent, id, owner).await?),
            (Owner::Account(account), Agent::Account(acting)) => {
                if acting == account {
                    return Ok(true);
                }

                Ok(self.access.share_a_project(acting, account).await?)
            }
            (Owner::Account(_), _) => Ok(false),
        }
    }

    /// Whether a reading copy the agent was let in to as a guest shows the asset.
    /// Once the copy closes, or while its project lies in the trash, nobody who came by a link sees it.
    async fn shown_to_guest(
        &self,
        guest: &Agent,
        id: &AssetId,
        owner: &Owner,
    ) -> Result<bool, AssetsError> {
        if let Owner::Project(project) = owner
            && self.access.lies_in_the_trash(project.as_str()).await?
        {
            return Ok(false);
        }
        let shown_by: Vec<ReadingCopyLink> = self
            .guest_access
            .subjects_of(guest)
            .await?
            .iter()
            .filter_map(guests::reading_copy_of)
            .collect();
        if shown_by.is_empty() {
            return Ok(false);
        }
        let now = self.clock.now();

        transactions::retrying!(&*self.transactions, |transaction| {
            let asked: Vec<&str> = shown_by.iter().map(ReadingCopyLink::as_str).collect();
            let open: Vec<Holder> = self
                .reading_copies
                .openings
                .openings_of(Some(&mut *transaction), &asked)
                .await?
                .into_iter()
                .filter(|(_, opening)| opening.open_until.is_none_or(|until| now < until))
                .map(|(copy, _)| Holder::ReadingCopy(ReadingCopyLink::from(copy.as_str())))
                .collect();

            Ok::<_, AssetsError>(
                self.uses
                    .uses_of(transaction, &[*id])
                    .await?
                    .into_iter()
                    .any(|(_, used)| open.contains(&used.by)),
            )
        })
    }

    /// Refuses unless the agent may change an asset of this owner:
    /// an author of the owning project, or the owning account itself.
    async fn assert_may_change(
        &self,
        agent: &Agent,
        owner: &Owner,
        otherwise: impl FnOnce() -> AssetsError,
    ) -> Result<(), AssetsError> {
        match owner {
            Owner::Project(project) => self.assert_may(agent, Act::Write, project, otherwise).await,
            Owner::Account(account) => {
                if matches!(agent, Agent::Account(acting) if acting == account) {
                    return Ok(());
                }

                Err(otherwise())
            }
        }
    }

    /// Refuses an asset still in use, as the places using it would show a hole.
    async fn assert_not_in_use(
        &self,
        transaction: &mut Transaction,
        id: &AssetId,
    ) -> Result<(), AssetsError> {
        if !self.uses.uses_of(transaction, &[*id]).await?.is_empty() {
            return Err(AssetsError::InUse);
        }

        Ok(())
    }

    /// Refuses unless the agent may act on the project.
    /// One who may read it but not act is told they are not an author, anyone else what `otherwise` gives.
    async fn assert_may(
        &self,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        otherwise: impl FnOnce() -> AssetsError,
    ) -> Result<(), AssetsError> {
        match self
            .authorizer
            .verdict(None, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(AssetsError::NotAnAuthor),
            Verdict::NotThere => Err(otherwise()),
        }
    }
}

fn not_found(id: &AssetId) -> AssetsError {
    AssetsError::Events(ServiceError::NotFound {
        aggregate: AggregateId::from(id),
        kind: KIND,
    })
}

impl KeepsReadingCopies for AssetsCore {
    type Refused = AssetsError;

    fn kept_reading_copies(&self) -> &dyn KnownReadingCopies {
        &*self.reading_copies.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
