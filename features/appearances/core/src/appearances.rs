use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{Act, Authorizer};
use clock::Clock;
use eventsourcing::Agent;
use projects_support::KnownProjects;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::appearance::{Place, Subject};
use crate::catalog::AppearanceCatalog;
use crate::error::AppearancesError;
use crate::link::{AssetLink, IdeaLink, ProjectLink};

/// What appearances keeps of its own: its list, the tombstones of what is gone, and the transactions they are written in.
pub struct AppearanceStores {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn AppearanceCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
}

/// What appearances keeps from other features' messages: which projects were deleted, and access.
pub struct Remembered {
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
}

#[derive(Clone)]
pub struct AppearancesCore {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn AppearanceCatalog>,
    tombstones: Arc<dyn Tombstones>,
    projects: Arc<dyn KnownProjects>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

impl AppearancesCore {
    pub fn new(
        stores: AppearanceStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let AppearanceStores {
            transactions,
            catalog,
            tombstones,
        } = stores;
        let Remembered { projects, access } = remembered;

        Self {
            transactions,
            catalog,
            tombstones,
            projects,
            access,
            authorizer,
            clock,
        }
    }

    /// Returns where an idea appears, to whoever may read the idea's project.
    /// An idea whose project is not known yet appears nowhere.
    pub async fn places_of_idea(
        &self,
        idea: &str,
        agent: &Agent,
    ) -> Result<Vec<Place>, AppearancesError> {
        let idea = an_idea(idea);
        self.assert_may_read_idea(&idea, agent).await?;

        Ok(self.catalog.places_of(&idea).await?)
    }

    /// Returns the scenes an asset appears in, to whoever may read the asset's project.
    /// An asset whose project is not known is not there, just as one whose project the agent may not read.
    /// So the answer never tells which assets exist in projects the agent cannot read.
    pub async fn places_of_asset(
        &self,
        asset: &str,
        agent: &Agent,
    ) -> Result<Vec<Place>, AppearancesError> {
        let asset = an_asset(asset);
        self.assert_may_read_asset(&asset, agent).await?;

        Ok(self.catalog.places_of(&asset).await?)
    }

    pub async fn may_follow_idea(
        &self,
        idea: &str,
        agent: &Agent,
    ) -> Result<bool, AppearancesError> {
        Ok(self.may_read(&an_idea(idea), agent).await?.unwrap_or(true))
    }

    pub async fn may_hear_of_idea(
        &self,
        idea: &str,
        agent: &Agent,
    ) -> Result<bool, AppearancesError> {
        Ok(self.may_read(&an_idea(idea), agent).await?.unwrap_or(false))
    }

    /// Stores that an idea appears in a place.
    /// The given project is the place's project.
    /// So an idea linked from another project is stored, but not shown anywhere.
    /// Nothing is stored for a place of a project that was deleted.
    pub async fn remember_appearance(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        place: &Place,
        version: u64,
        project: Option<&str>,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            if self.is_of_a_deleted_project(transaction, project).await? {
                return Ok(());
            }
            if let Some(project) = project {
                self.catalog
                    .remember_place_project(transaction, place, &ProjectLink::from(project))
                    .await?;
            }
            self.catalog
                .remember(transaction, &an_idea(idea), place, version)
                .await?;

            Ok(())
        })
    }

    /// Stores which project an asset belongs to, as the assets feature told it when the asset was uploaded.
    /// An asset of an account's own has no project, and appears nowhere.
    pub async fn remember_asset_project(
        &self,
        within: Option<&mut Transaction>,
        asset: &str,
        project: &str,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project(transaction, &an_asset(asset), &ProjectLink::from(project))
                .await?;

            Ok(())
        })
    }

    /// Stores the assets a scene holds in its text, as the scene told them at a version.
    /// They replace the assets it told before.
    /// The given project is the scene's project.
    /// Nothing is stored for a scene of a project that was deleted.
    pub async fn remember_place_assets(
        &self,
        within: Option<&mut Transaction>,
        place: &Place,
        assets: &[String],
        version: u64,
        project: Option<&str>,
    ) -> Result<(), AppearancesError> {
        let assets: Vec<AssetLink> = assets
            .iter()
            .map(|asset| AssetLink::from(asset.as_str()))
            .collect();

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self.is_of_a_deleted_project(transaction, project).await? {
                return Ok(());
            }
            if let Some(project) = project {
                self.catalog
                    .remember_place_project(transaction, place, &ProjectLink::from(project))
                    .await?;
            }
            self.catalog
                .remember_assets(transaction, place, &assets, version)
                .await?;

            Ok(())
        })
    }

    async fn is_of_a_deleted_project(
        &self,
        transaction: &mut Transaction,
        project: Option<&str>,
    ) -> Result<bool, AppearancesError> {
        let Some(project) = project else {
            return Ok(false);
        };

        Ok(self.projects.is_deleted(Some(transaction), project).await?)
    }

    pub async fn forget_appearance(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        place: &Place,
        version: u64,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget(transaction, &an_idea(idea), place, version)
                .await?;

            Ok(())
        })
    }

    /// Notes whether a place lies in the trash, as told at the place's version.
    /// The subjects that appear there are left out of it, or shown there again, with it.
    pub async fn note_place_trashing(
        &self,
        within: Option<&mut Transaction>,
        place: &Place,
        in_the_trash: bool,
        version: u64,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .note_trashing(transaction, place, in_the_trash, version)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_place(
        &self,
        within: Option<&mut Transaction>,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog.forget_place(transaction, place, at).await?;

            Ok(())
        })
    }

    /// Forgets every place of a deleted project, sections included.
    /// The outline does not report each of these places as gone when its project is deleted, so they are all forgotten here.
    pub async fn forget_places_of_project(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), AppearancesError> {
        let laid = at.max(self.clock.now());
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects.forget(transaction, project, laid).await?;
            self.catalog
                .forget_places_of_project(transaction, &ProjectLink::from(project), laid)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_idea(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        at: OffsetDateTime,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget_subject(transaction, &an_idea(idea), at)
                .await?;

            Ok(())
        })
    }

    /// Forgets every scene a deleted asset appeared in, for good.
    pub async fn forget_asset(
        &self,
        within: Option<&mut Transaction>,
        asset: &str,
        at: OffsetDateTime,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget_subject(transaction, &an_asset(asset), at)
                .await?;

            Ok(())
        })
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AppearancesError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            self.catalog
                .forget_projects_of_subjects_long_gone(transaction)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }

    /// Refuses unless the agent may read the idea's project, as if the idea were not there.
    /// An idea whose project is not known yet is refused to nobody.
    async fn assert_may_read_idea(
        &self,
        idea: &Subject,
        agent: &Agent,
    ) -> Result<(), AppearancesError> {
        if !self.may_read(idea, agent).await?.unwrap_or(true) {
            return Err(AppearancesError::NotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may read the asset's project, as if the asset were not there.
    /// An asset whose project is not known is refused to everyone.
    async fn assert_may_read_asset(
        &self,
        asset: &Subject,
        agent: &Agent,
    ) -> Result<(), AppearancesError> {
        if !self.may_read(asset, agent).await?.unwrap_or(false) {
            return Err(AppearancesError::NotThere);
        }

        Ok(())
    }

    async fn may_read(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Option<bool>, AppearancesError> {
        let Some(project) = self.catalog.project_of(subject).await? else {
            return Ok(None);
        };

        Ok(Some(
            self.authorizer
                .may(None, agent, Act::Read, project.as_str())
                .await?,
        ))
    }
}

/// The stored roles decide who may see what.
impl KeepsAccess for AppearancesCore {
    type Refused = AppearancesError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

fn an_idea(id: &str) -> Subject {
    Subject::Idea(IdeaLink::from(id))
}

fn an_asset(id: &str) -> Subject {
    Subject::Asset(AssetLink::from(id))
}

#[async_trait::async_trait]
impl ideas_support::HearsIdeaProjects for AppearancesCore {
    type Refused = AppearancesError;

    /// Stores which project an idea belongs to. The project comes only from the ideas feature, never from where the idea is linked. So a link from another project does not change the idea's project.
    async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), AppearancesError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project(transaction, &an_idea(idea), &ProjectLink::from(project))
                .await?;

            Ok(())
        })
    }
}
