use std::sync::Arc;

use accounts_contract::refused as accounts_refused;
use accounts_core::AccountsCore;
use admitting::Caller::SignedIn;
use admitting::Routes;
use async_trait::async_trait;
use axum::Extension;
use axum::Json;
use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::routing::MethodRouter;
use clock::Clock;
use clock::text;
use eventsourcing::Agent;
use live::{About, Broadcaster, Refused, Subscribed, Teller, Topic};
use messaging::{
    DeadLetter, DeadLetterFilter, DeadLettersFound, DeadLettersSummary, Deliveries, DeliveryError,
    InProcessDispatcher, ListenerName, Message, Queued, Wakes,
};
use messaging_contract::{
    RefusalDTO, RefusalsFilterDTO, RefusalsFoundDTO, RefusalsSummaryDTO, RefusingListenerDTO,
    refused,
};
use serde::Deserialize;
use serde_json::json;
use serving::Problem;
use time::OffsetDateTime;

const REFUSALS: &str = "refusals";

/// How many refusals are shown unless more are asked for, and the most that may be.
const SHOWN: i64 = 20;
const AT_MOST: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusalChanges;

#[derive(Clone)]
struct Refusals {
    deliveries: Arc<dyn Deliveries>,
    dispatcher: Arc<InProcessDispatcher>,
    clock: Arc<dyn Clock>,
}

/// The refusals, followed live.
/// In local mode anyone may follow them; when there are accounts, only an operator may.
pub struct RefusalsTopic {
    pub broadcaster: Broadcaster<RefusalChanges>,
    pub operators: Option<AccountsCore>,
}

#[async_trait]
impl Topic for RefusalsTopic {
    fn named(&self) -> &'static str {
        REFUSALS
    }

    async fn subscribe(&self, agent: &Agent, _about: &About) -> Result<Subscribed, Refused> {
        if let Some(operators) = &self.operators
            && !operators
                .operates(agent)
                .await
                .map_err(|_| Refused::Failed)?
        {
            return Err(Refused::NotThere);
        }

        Ok(Subscribed::hearing(self.broadcaster.hear(RefusalChanges)))
    }
}

async fn operators_only(
    State(accounts): State<AccountsCore>,
    Extension(agent): Extension<Agent>,
    request: Request,
    next: Next,
) -> Response {
    match accounts.operates(&agent).await {
        Ok(true) => next.run(request).await,
        Ok(false) => Problem::forbidden(
            accounts_refused::NOT_AN_OPERATOR,
            "only an operator sees what was refused",
        )
        .into_response(),
        Err(failed) => Problem::unexpected(failed).into_response(),
    }
}

/// The refusals, for callers signed in; when there are accounts, only for an operator.
/// The refusals show what went wrong inside, and acknowledging or retrying them is the operator's job.
pub fn router(
    deliveries: Arc<dyn Deliveries>,
    dispatcher: Arc<InProcessDispatcher>,
    clock: Arc<dyn Clock>,
    operators: Option<AccountsCore>,
) -> Routes {
    let for_operators = |method_router: MethodRouter<Refusals>| match &operators {
        Some(accounts) => method_router.layer(middleware::from_fn_with_state(
            accounts.clone(),
            operators_only,
        )),
        None => method_router,
    };

    Routes::new()
        .route("/refusals", for_operators(routing::get(found)), &[SignedIn])
        .route(
            "/refusals/summary",
            for_operators(routing::get(summary)),
            &[SignedIn],
        )
        .route(
            "/refusals/retry",
            for_operators(routing::post(retry_all)),
            &[SignedIn],
        )
        .route(
            "/refusals/{id}/acknowledge",
            for_operators(routing::post(acknowledge)),
            &[SignedIn],
        )
        .route(
            "/refusals/{id}/retry",
            for_operators(routing::post(retry)),
            &[SignedIn],
        )
        .with_state(Refusals {
            deliveries,
            dispatcher,
            clock,
        })
}

pub struct TellingDeliveries {
    kept: Arc<dyn Deliveries>,
    teller: Teller<RefusalChanges>,
}

impl TellingDeliveries {
    pub fn around(kept: Arc<dyn Deliveries>, broadcaster: Broadcaster<RefusalChanges>) -> Self {
        Self {
            kept,
            teller: Teller::new(broadcaster),
        }
    }

    fn told(&self, outcome: Result<(), DeliveryError>) -> Result<(), DeliveryError> {
        if outcome.is_ok() {
            self.teller.tell(
                RefusalChanges,
                REFUSALS,
                json!({ "name": "REFUSALS_CHANGED" }),
            );
        }

        outcome
    }
}

#[async_trait]
impl Deliveries for TellingDeliveries {
    async fn enqueue(
        &self,
        listener: &ListenerName,
        message: &Message,
    ) -> Result<(), DeliveryError> {
        self.kept.enqueue(listener, message).await
    }

    async fn enqueue_all(
        &self,
        deliveries: &[(ListenerName, Message)],
    ) -> Result<(), DeliveryError> {
        self.kept.enqueue_all(deliveries).await
    }

    async fn claim_due(
        &self,
        listener: &ListenerName,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<Vec<Queued>, DeliveryError> {
        self.kept.claim_due(listener, now, at_most).await
    }

    async fn mark_as_handled(&self, queued: &Queued) -> Result<(), DeliveryError> {
        self.kept.mark_as_handled(queued).await
    }

    async fn mark_as_refused(
        &self,
        queued: &Queued,
        why: &str,
        again_at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        self.kept.mark_as_refused(queued, why, again_at).await
    }

    async fn give_up(
        &self,
        queued: &Queued,
        why: &str,
        at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        self.told(self.kept.give_up(queued, why, at).await)
    }

    async fn dead_letters(&self) -> Result<Vec<DeadLetter>, DeliveryError> {
        self.kept.dead_letters().await
    }

    async fn dead_letters_found(
        &self,
        filter: &DeadLetterFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<DeadLettersFound, DeliveryError> {
        self.kept.dead_letters_found(filter, now, at_most).await
    }

    async fn dead_letters_summary(&self) -> Result<DeadLettersSummary, DeliveryError> {
        self.kept.dead_letters_summary().await
    }

    async fn retry_all(
        &self,
        filter: &DeadLetterFilter,
        at: OffsetDateTime,
    ) -> Result<(), DeliveryError> {
        self.told(self.kept.retry_all(filter, at).await)
    }

    async fn retry(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        self.told(self.kept.retry(dead_letter, at).await)
    }

    async fn acknowledge(&self, dead_letter: i64, at: OffsetDateTime) -> Result<(), DeliveryError> {
        self.told(self.kept.acknowledge(dead_letter, at).await)
    }

    async fn forget_old_dead_letters(
        &self,
        before: OffsetDateTime,
        at_most: i64,
    ) -> Result<u64, DeliveryError> {
        self.kept.forget_old_dead_letters(before, at_most).await
    }

    async fn waiting(&self) -> Result<usize, DeliveryError> {
        self.kept.waiting().await
    }

    async fn wakes(&self) -> Result<Box<dyn Wakes>, DeliveryError> {
        self.kept.wakes().await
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
    State(refusals): State<Refusals>,
    Query(asked): Query<Asked>,
) -> Result<Json<RefusalsFoundDTO>, Problem> {
    let filter = DeadLetterFilter {
        listener: asked.listener.as_deref().map(to_listener).transpose()?,
        acknowledged_too: asked.acknowledged_too,
    };
    let now = refusals.clock.now();
    let found = refusals
        .deliveries
        .dead_letters_found(
            &filter,
            now,
            asked.at_most.unwrap_or(SHOWN).clamp(1, AT_MOST),
        )
        .await
        .map_err(Problem::unexpected)?;

    Ok(Json(RefusalsFoundDTO {
        refusals: found
            .letters
            .iter()
            .map(|letter| to_dto(letter, &refusals.dispatcher, now))
            .collect(),
        matching: found.matching,
        too_old: found.too_old,
        listeners: found
            .listeners
            .into_iter()
            .map(|(listener, refused)| RefusingListenerDTO {
                listener: listener.to_string(),
                refused,
            })
            .collect(),
    }))
}

async fn summary(State(refusals): State<Refusals>) -> Result<Json<RefusalsSummaryDTO>, Problem> {
    let summary = refusals
        .deliveries
        .dead_letters_summary()
        .await
        .map_err(Problem::unexpected)?;

    Ok(Json(RefusalsSummaryDTO {
        any: summary.any,
        newest_not_acknowledged: summary.newest_not_acknowledged,
    }))
}

async fn retry_all(
    State(refusals): State<Refusals>,
    Json(filter): Json<RefusalsFilterDTO>,
) -> Result<StatusCode, Problem> {
    let filter = DeadLetterFilter {
        listener: filter.listener.as_deref().map(to_listener).transpose()?,
        acknowledged_too: filter.acknowledged_too,
    };
    refusals
        .deliveries
        .retry_all(&filter, refusals.clock.now())
        .await
        .map_err(Problem::unexpected)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_listener(named: &str) -> Result<ListenerName, Problem> {
    ListenerName::parse(named)
        .map_err(|_| Problem::rejected(refused::LISTENER_INVALID, "this is no listener's name"))
}

async fn retry(
    State(refusals): State<Refusals>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Problem> {
    let now = refusals.clock.now();
    let dead = refusals
        .deliveries
        .dead_letters()
        .await
        .map_err(Problem::unexpected)?;
    if dead
        .iter()
        .any(|letter| letter.id == id && !letter.may_be_tried_again(now))
    {
        return Err(Problem::refused(
            refused::TOO_LATE_TO_TRY_AGAIN,
            "a change this old is not tried again, as what it was about may be gone for good",
        ));
    }
    refusals
        .deliveries
        .retry(id, now)
        .await
        .map_err(Problem::unexpected)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn acknowledge(
    State(refusals): State<Refusals>,
    Path(id): Path<i64>,
) -> Result<StatusCode, Problem> {
    refusals
        .deliveries
        .acknowledge(id, refusals.clock.now())
        .await
        .map_err(Problem::unexpected)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_dto(dead: &DeadLetter, dispatcher: &InProcessDispatcher, now: OffsetDateTime) -> RefusalDTO {
    RefusalDTO {
        id: dead.id,
        listener: dead.listener.to_string(),
        routing: dead.message.routing.to_string(),
        attempts: dead.attempts,
        why: dead.why.clone(),
        plainly: dispatcher.when_refused(&dead.listener).map(str::to_owned),
        occurred_at: text::serialize(dead.message.occurred_at),
        given_up_at: text::serialize(dead.given_up_at),
        acknowledged_at: dead.acknowledged_at.map(text::serialize),
        may_be_tried_again: dead.may_be_tried_again(now),
    }
}
