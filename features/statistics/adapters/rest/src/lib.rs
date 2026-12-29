mod transformer;

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use async_trait::async_trait;
use axum::extract::{Query, State};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use live::{About, AccessWatch, Broadcaster, Gate, GatedTopic, Teller, Topic};
use serde::Deserialize;
use serving::Problem;
use statistics_contract::WordCountDTO;
use statistics_core::{
    CatalogError, CountToTell, ProjectLink, SceneLink, StatisticsCore, StatisticsError, WordCount,
    WordCountCatalog,
};
use time::OffsetDateTime;
use transactions::Transaction;

pub fn router(statistics: StatisticsCore) -> Routes {
    Routes::new()
        .route(
            "/statistics/word-counts",
            routing::get(word_counts),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(statistics)
}

struct StatisticsGate(StatisticsCore);

#[async_trait]
impl Gate for StatisticsGate {
    async fn admits(
        &self,
        agent: &Agent,
        project: &str,
    ) -> Result<bool, Box<dyn Error + Send + Sync>> {
        Ok(self.0.may_follow(project, agent).await?)
    }

    async fn watch(&self, project: &str) -> AccessWatch {
        self.0.watch_access(project)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WordCountChanges(#[serde(with = "live::as_text")] pub ProjectLink);

impl Display for WordCountChanges {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

fn word_count_changes_of(about: &About) -> Option<WordCountChanges> {
    about
        .get("project")
        .map(|project| WordCountChanges(ProjectLink::from(project.as_str())))
}

pub fn topic(
    statistics: StatisticsCore,
    broadcaster: Broadcaster<WordCountChanges>,
) -> Arc<dyn Topic> {
    Arc::new(GatedTopic::new(
        "word-counts",
        broadcaster,
        word_count_changes_of,
        Arc::new(StatisticsGate(statistics)),
    ))
}

pub struct TellingWordCounts {
    kept: Arc<dyn WordCountCatalog>,
    teller: Arc<Teller<WordCountChanges>>,
}

impl TellingWordCounts {
    pub fn around(kept: Arc<dyn WordCountCatalog>, teller: Teller<WordCountChanges>) -> Self {
        Self {
            kept,
            teller: Arc::new(teller),
        }
    }

    fn tell_after(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        scene: &SceneLink,
        words: u64,
    ) {
        let (teller, project, scene) = (self.teller.clone(), project.clone(), scene.to_string());
        transaction.after_commit(async move {
            let event = WordCountDTO {
                scene: scene.clone(),
                words,
            };
            teller.tell(WordCountChanges(project), &scene, event);
        });
    }
}

#[async_trait]
impl WordCountCatalog for TellingWordCounts {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        project: &ProjectLink,
        words: u64,
        version: u64,
    ) -> Result<Option<u64>, CatalogError> {
        let kept = self
            .kept
            .keep(transaction, scene, project, words, version)
            .await?;
        if let Some(words) = kept {
            self.tell_after(transaction, project, scene, words);
        }

        Ok(kept)
    }

    async fn forget_scene(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.kept.forget_scene(transaction, scene, at).await
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        scene: &SceneLink,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Option<CountToTell>, CatalogError> {
        let told = self
            .kept
            .note_trashing(transaction, scene, in_the_trash, version)
            .await?;
        if let Some(count) = &told {
            self.tell_after(transaction, &count.project, scene, count.words);
        }

        Ok(told)
    }

    async fn in_project(&self, project: &ProjectLink) -> Result<Vec<WordCount>, CatalogError> {
        self.kept.in_project(project).await
    }
}

#[derive(Deserialize)]
struct InProject {
    project: String,
}

async fn word_counts(
    State(statistics): State<StatisticsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InProject>,
) -> Result<Json<Vec<WordCountDTO>>, Problem> {
    let counts = statistics
        .word_counts(&asked.project, &agent)
        .await
        .map_err(|refusal| match refusal {
            StatisticsError::ProjectNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
            beyond_reach => Problem::unexpected(beyond_reach),
        })?;

    Ok(Json(counts.iter().map(transformer::to_dto).collect()))
}
