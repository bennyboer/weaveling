mod telling;
mod transformer;

#[cfg(test)]
mod routes_tests;

use std::str::FromStr;
use std::sync::Arc;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use async_trait::async_trait;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json};
use clock::Clock;
use eventsourcing::Agent;
use live::{About, Broadcaster, Refused, Subscribed, Topic};
use messaging::ListenerName;
use refusals_contract::{RefusalsFilterDTO, RefusalsFoundDTO, RefusalsSummaryDTO, refused};
use refusals_core::{RefusalFilter, RefusalId, RefusalsCore, RefusalsError};
use serde::Deserialize;
use serving::Problem;

pub use telling::{RefusalChanges, TellingRefusals};

const REFUSALS: &str = "refusals";

/// How many refusals are shown unless more are asked for, and the most that may be.
const SHOWN: i64 = 20;
const AT_MOST: i64 = 1000;

/// The refusals, for callers signed in; when there are accounts, only for an operator.
/// The refusals show what went wrong inside, and acknowledging or retrying them is the operator's job.
pub fn router(refusals: RefusalsCore, clock: Arc<dyn Clock>) -> Routes {
    Routes::new()
        .route(
            "/refusals",
            routing::get(found),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/summary",
            routing::get(summary),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/retry",
            routing::post(try_again_all),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/let-go",
            routing::post(let_go_settled),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/{id}/let-go",
            routing::post(let_go),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/{id}/acknowledge",
            routing::post(acknowledge),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/refusals/{id}/retry",
            routing::post(try_again),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(Refusals { refusals, clock })
}

#[derive(Clone)]
struct Refusals {
    refusals: RefusalsCore,
    clock: Arc<dyn Clock>,
}

/// The refusals, followed live; only whoever may see them may follow them.
pub fn topic(refusals: RefusalsCore, broadcaster: Broadcaster<RefusalChanges>) -> Arc<dyn Topic> {
    Arc::new(RefusalsTopic {
        refusals,
        broadcaster,
    })
}

struct RefusalsTopic {
    refusals: RefusalsCore,
    broadcaster: Broadcaster<RefusalChanges>,
}

#[async_trait]
impl Topic for RefusalsTopic {
    fn named(&self) -> &'static str {
        REFUSALS
    }

    async fn subscribe(&self, agent: &Agent, _about: &About) -> Result<Subscribed, Refused> {
        if !self
            .refusals
            .may_follow(agent)
            .await
            .map_err(|_| Refused::Failed)?
        {
            return Err(Refused::NotThere);
        }

        Ok(Subscribed::hearing(self.broadcaster.hear(RefusalChanges)))
    }
}

/// Which refusals are asked for: those of one listener or of all of them,
/// the acknowledged too or not, and how many at most.
#[derive(Deserialize)]
struct Asked {
    listener: Option<String>,
    #[serde(default)]
    acknowledged_too: bool,
    at_most: Option<i64>,
}

async fn found(
    State(Refusals { refusals, clock }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<Asked>,
) -> Result<Json<RefusalsFoundDTO>, Problem> {
    let filter = crate::to_filter(asked.listener.as_deref(), asked.acknowledged_too)?;
    let found = refusals
        .found(
            &filter,
            asked.at_most.unwrap_or(SHOWN).clamp(1, AT_MOST),
            &agent,
        )
        .await
        .map_err(crate::problem_of)?;

    Ok(Json(crate::transformer::to_found_dto(found, clock.now())))
}

async fn summary(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
) -> Result<Json<RefusalsSummaryDTO>, Problem> {
    let summary = refusals.summary(&agent).await.map_err(crate::problem_of)?;

    Ok(Json(crate::transformer::to_summary_dto(summary)))
}

async fn try_again_all(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Json(filter): Json<RefusalsFilterDTO>,
) -> Result<StatusCode, Problem> {
    let filter = crate::to_filter(filter.listener.as_deref(), filter.acknowledged_too)?;
    refusals
        .try_again_all(&filter, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn try_again(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Path(refusal): Path<String>,
) -> Result<StatusCode, Problem> {
    refusals
        .try_again(crate::to_refusal_id(&refusal)?, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn let_go_settled(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Json(filter): Json<RefusalsFilterDTO>,
) -> Result<StatusCode, Problem> {
    let filter = crate::to_filter(filter.listener.as_deref(), filter.acknowledged_too)?;
    refusals
        .let_go_settled(&filter, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn let_go(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Path(refusal): Path<String>,
) -> Result<StatusCode, Problem> {
    refusals
        .let_go(crate::to_refusal_id(&refusal)?, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn acknowledge(
    State(Refusals { refusals, .. }): State<Refusals>,
    Extension(agent): Extension<Agent>,
    Path(refusal): Path<String>,
) -> Result<StatusCode, Problem> {
    refusals
        .acknowledge(crate::to_refusal_id(&refusal)?, &agent)
        .await
        .map_err(crate::problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn problem_of(refusal: RefusalsError) -> Problem {
    match refusal {
        RefusalsError::NotAnOperator => Problem::forbidden(refused::NOT_AN_OPERATOR, refusal),
        RefusalsError::TooLateToTryAgain => {
            Problem::refused(refused::TOO_LATE_TO_TRY_AGAIN, refusal)
        }
        beyond_reach => Problem::unexpected(beyond_reach),
    }
}

fn to_filter(listener: Option<&str>, acknowledged_too: bool) -> Result<RefusalFilter, Problem> {
    Ok(RefusalFilter {
        listener: listener
            .map(|named| {
                ListenerName::parse(named).map_err(|_| {
                    Problem::rejected(refused::LISTENER_INVALID, "this is no listener's name")
                })
            })
            .transpose()?,
        acknowledged_too,
    })
}

fn to_refusal_id(written: &str) -> Result<RefusalId, Problem> {
    RefusalId::from_str(written)
        .map_err(|_| Problem::rejected(serving::UNREADABLE, "this is no refusal's id"))
}
