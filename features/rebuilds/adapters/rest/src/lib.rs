mod telling;
mod transformer;

#[cfg(test)]
mod routes_tests;

use std::sync::Arc;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use async_trait::async_trait;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use live::{About, Broadcaster, Refused, Subscribed, Topic};
use rebuilds_contract::{RebuildsDTO, RebuildsSummaryDTO, refused};
use rebuilds_core::{RebuildsCore, RebuildsError};
use serving::Problem;

pub use telling::{RebuildChanges, TellingRebuilds};

const REBUILDS: &str = "rebuilds";

/// The rebuilds, for callers signed in; when there are accounts, only for an operator.
/// They show how each list stands inside, and starting one is the operator's job.
pub fn router(rebuilds: RebuildsCore) -> Routes {
    Routes::new()
        .route(
            "/rebuilds",
            routing::get(all),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/rebuilds/summary",
            routing::get(summary),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/rebuilds/{list}",
            routing::post(rebuild),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(rebuilds)
}

/// The rebuilds, followed live; only whoever may see them may follow them.
pub fn topic(rebuilds: RebuildsCore, broadcaster: Broadcaster<RebuildChanges>) -> Arc<dyn Topic> {
    Arc::new(RebuildsTopic {
        rebuilds,
        broadcaster,
    })
}

struct RebuildsTopic {
    rebuilds: RebuildsCore,
    broadcaster: Broadcaster<RebuildChanges>,
}

#[async_trait]
impl Topic for RebuildsTopic {
    fn named(&self) -> &'static str {
        REBUILDS
    }

    async fn subscribe(&self, agent: &Agent, _about: &About) -> Result<Subscribed, Refused> {
        if !self
            .rebuilds
            .may_follow(agent)
            .await
            .map_err(|_| Refused::Failed)?
        {
            return Err(Refused::NotThere);
        }

        Ok(Subscribed::hearing(self.broadcaster.hear(RebuildChanges)))
    }
}

async fn all(
    State(rebuilds): State<RebuildsCore>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<RebuildsDTO>, Problem> {
    let all = rebuilds.all(&agent).await.map_err(crate::problem_of)?;

    Ok(Json(RebuildsDTO {
        lists: all.into_iter().map(crate::transformer::to_dto).collect(),
    }))
}

async fn summary(
    State(rebuilds): State<RebuildsCore>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<RebuildsSummaryDTO>, Problem> {
    let running = rebuilds.running(&agent).await.map_err(crate::problem_of)?;

    Ok(Json(RebuildsSummaryDTO { running }))
}

async fn rebuild(
    State(rebuilds): State<RebuildsCore>,
    Extension(agent): Extension<Agent>,
    Path(list): Path<String>,
) -> Result<StatusCode, Problem> {
    rebuilds
        .rebuild(&list, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::ACCEPTED)
}

fn problem_of(refusal: RebuildsError) -> Problem {
    match refusal {
        RebuildsError::NotAnOperator => Problem::forbidden(refused::NOT_AN_OPERATOR, refusal),
        RebuildsError::UnknownList => Problem::not_found(refused::UNKNOWN_LIST, refusal),
        RebuildsError::AlreadyRunning => Problem::refused(refused::ALREADY_RUNNING, refusal),
        beyond_reach => Problem::unexpected(beyond_reach),
    }
}
