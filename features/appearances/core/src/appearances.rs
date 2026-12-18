use std::sync::Arc;

use access::{HearsAccess, KeptAccess, Role};
use async_trait::async_trait;
use authorizing::{Act, Authorizer};
use clock::Clock;
use eventsourcing::{AccountId, Agent, Version};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

use crate::appearance::{Place, Subject};
use crate::catalog::AppearanceCatalog;
use crate::error::AppearancesError;
use crate::link::{AssetLink, IdeaLink, ProjectLink};

#[derive(Clone)]
pub struct AppearancesCore {
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn AppearanceCatalog>,
    access: KeptAccess,
    authorizer: Arc<dyn Authorizer>,
    clock: Arc<dyn Clock>,
}

impl AppearancesCore {
    pub fn new(
        transactions: Arc<dyn Transactions>,
        catalog: Arc<dyn AppearanceCatalog>,
        access: KeptAccess,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            transactions,
            catalog,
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

    /// Stores which project an idea belongs to.
    /// The project comes only from the ideas feature, never from where the idea is linked.
    /// So a link from another project does not change the idea's project.
    pub async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project(transaction, &an_idea(idea), &ProjectLink::from(project))
                .await?;

            Ok(())
        })
    }

    /// Stores that an idea appears in a place.
    /// The given project is the place's project.
    /// So an idea linked from another project is stored, but not shown anywhere.
    pub async fn remember_appearance(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        place: &Place,
        version: u64,
        project: Option<&str>,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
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
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_project(transaction, &an_asset(asset), &ProjectLink::from(project))
                .await?;

            Ok(())
        })
    }

    /// Stores the assets a scene holds in its text, as the scene told them at a version.
    /// They replace the assets it told before.
    /// The given project is the scene's project.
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

        transacting::joining!(&*self.transactions, within, |transaction| {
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

    pub async fn forget_appearance(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        place: &Place,
        version: u64,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget(transaction, &an_idea(idea), place, version)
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
        transacting::joining!(&*self.transactions, within, |transaction| {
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
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget_places_of_project(transaction, &ProjectLink::from(project), at)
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
        transacting::joining!(&*self.transactions, within, |transaction| {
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
        transacting::joining!(&*self.transactions, within, |transaction| {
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
        transacting::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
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
                .may(agent, Act::Read, project.as_str())
                .await?,
        ))
    }
}

#[async_trait]
impl HearsAccess for AppearancesCore {
    type Refused = AppearancesError;

    /// Stores an account's role in a project, or that the account is no longer a member.
    /// The members feature reports this at a version.
    /// The stored roles decide who may see what.
    async fn remember_role(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_role(
                    transaction,
                    project,
                    account,
                    version,
                    role,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, AppearancesError>(())
        })
    }

    /// Stores that a project's members were disbanded because the project was deleted.
    /// After this, nobody is a member of the project.
    async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_disbanded(transaction, project, version, self.clock.now())
                .await?;

            Ok::<_, AppearancesError>(())
        })
    }

    /// Stores whether a project is in the trash, as the projects feature reported it at a version.
    async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AppearancesError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_trash(transaction, project, version, in_the_trash)
                .await?;

            Ok::<_, AppearancesError>(())
        })
    }
}

fn an_idea(id: &str) -> Subject {
    Subject::Idea(IdeaLink::from(id))
}

fn an_asset(id: &str) -> Subject {
    Subject::Asset(AssetLink::from(id))
}
