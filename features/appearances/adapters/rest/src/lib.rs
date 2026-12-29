mod transformer;

use std::sync::Arc;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use appearances_contract::{IdeaPlacesDTO, PlaceDTO};
use appearances_core::{
    AppearanceCatalog, AppearancesCore, AppearancesError, AssetLink, CatalogError, Place,
    ProjectLink, Subject,
};
use async_trait::async_trait;
use axum::extract::{Query, State};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use live::{About, Broadcaster, Refused, Subscribed, Teller, Topic};

use crate::guarding::ReadableBy;
use serde::Deserialize;
use serving::Problem;
use time::OffsetDateTime;
use transactions::Transaction;

mod guarding;

pub fn router(appearances: AppearancesCore) -> Routes {
    Routes::new()
        .route(
            "/appearances",
            routing::get(places_of),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(appearances)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AppearanceChanges(#[serde(with = "live::as_text")] pub String);

pub struct AppearancesTopic {
    appearances: AppearancesCore,
    broadcaster: Broadcaster<AppearanceChanges>,
}

impl AppearancesTopic {
    pub fn new(appearances: AppearancesCore, broadcaster: Broadcaster<AppearanceChanges>) -> Self {
        Self {
            appearances,
            broadcaster,
        }
    }
}

#[async_trait]
impl Topic for AppearancesTopic {
    fn named(&self) -> &'static str {
        "appearances"
    }

    async fn subscribe(&self, agent: &Agent, about: &About) -> Result<Subscribed, Refused> {
        let Some(idea) = about.get("idea") else {
            return Err(Refused::NotThere);
        };

        match self.appearances.may_follow_idea(idea, agent).await {
            Ok(true) => Ok(Subscribed::hearing(
                self.broadcaster.hear(AppearanceChanges(idea.clone())),
            )
            .sifted(Arc::new(ReadableBy {
                agent: agent.clone(),
                appearances: self.appearances.clone(),
            }))),
            Ok(false) => Err(Refused::NotThere),
            Err(_) => Err(Refused::Failed),
        }
    }
}

pub struct TellingAppearances {
    kept: Arc<dyn AppearanceCatalog>,
    teller: Arc<Teller<AppearanceChanges>>,
}

impl TellingAppearances {
    pub fn around(kept: Arc<dyn AppearanceCatalog>, teller: Teller<AppearanceChanges>) -> Self {
        Self {
            kept,
            teller: Arc::new(teller),
        }
    }

    fn tell_after(&self, transaction: &mut Transaction, subjects: Vec<Subject>) {
        let (kept, teller) = (self.kept.clone(), self.teller.clone());

        transaction.after_commit(async move {
            for subject in subjects {
                let Subject::Idea(idea) = &subject else {
                    continue;
                };
                teller
                    .tell_latest(
                        AppearanceChanges(idea.as_str().to_owned()),
                        idea.as_str(),
                        async {
                            kept.places_of(&subject)
                                .await
                                .ok()
                                .map(|places| IdeaPlacesDTO {
                                    places: places.iter().map(transformer::to_dto).collect(),
                                })
                        },
                    )
                    .await;
            }
        });
    }
}

#[async_trait]
impl AppearanceCatalog for TellingAppearances {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember(transaction, subject, place, version)
            .await?;
        self.tell_after(transaction, vec![subject.clone()]);

        Ok(())
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.kept
            .forget(transaction, subject, place, version)
            .await?;
        self.tell_after(transaction, vec![subject.clone()]);

        Ok(())
    }

    async fn remember_assets(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        assets: &[AssetLink],
        version: u64,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember_assets(transaction, place, assets, version)
            .await
    }

    async fn forget_subject(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.forget_subject(transaction, subject, at).await?;
        self.tell_after(transaction, vec![subject.clone()]);

        Ok(())
    }

    async fn forget_place(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        let appeared = self.kept.forget_place(transaction, place, at).await?;
        self.tell_after(transaction, appeared.clone());

        Ok(appeared)
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Vec<Subject>, CatalogError> {
        let appearing = self
            .kept
            .note_trashing(transaction, place, in_the_trash, version)
            .await?;
        self.tell_after(transaction, appearing.clone());

        Ok(appearing)
    }

    async fn forget_projects_of_subjects_long_gone(
        &self,
        transaction: &mut Transaction,
    ) -> Result<(), CatalogError> {
        self.kept
            .forget_projects_of_subjects_long_gone(transaction)
            .await
    }

    async fn places_of(&self, subject: &Subject) -> Result<Vec<Place>, CatalogError> {
        self.kept.places_of(subject).await
    }

    async fn remember_project(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember_project(transaction, subject, project)
            .await?;
        self.tell_after(transaction, vec![subject.clone()]);

        Ok(())
    }

    async fn project_of(&self, subject: &Subject) -> Result<Option<ProjectLink>, CatalogError> {
        self.kept.project_of(subject).await
    }

    async fn forget_places_of_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        let appeared = self
            .kept
            .forget_places_of_project(transaction, project, at)
            .await?;
        self.tell_after(transaction, appeared.clone());

        Ok(appeared)
    }

    async fn remember_place_project(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.kept
            .remember_place_project(transaction, place, project)
            .await
    }
}

/// What is asked about: an idea or an asset, never both.
#[derive(Deserialize)]
struct Asked {
    idea: Option<String>,
    asset: Option<String>,
}

async fn places_of(
    State(appearances): State<AppearancesCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<Asked>,
) -> Result<Json<Vec<PlaceDTO>>, Problem> {
    let places = match (asked.idea, asked.asset) {
        (Some(idea), None) => appearances.places_of_idea(&idea, &agent).await,
        (None, Some(asset)) => appearances.places_of_asset(&asset, &agent).await,
        _ => {
            return Err(Problem::rejected(
                serving::UNREADABLE,
                "ask where one idea or one asset appears",
            ));
        }
    }
    .map_err(|refusal| match refusal {
        AppearancesError::NotThere => Problem::not_found(serving::NOT_FOUND, refusal),
        beyond_reach => Problem::unexpected(beyond_reach),
    })?;

    Ok(Json(places.iter().map(transformer::to_dto).collect()))
}
