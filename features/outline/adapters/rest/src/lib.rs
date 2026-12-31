mod transformer;

use std::error::Error;
use std::sync::Arc;

use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use async_trait::async_trait;
use axum::Extension;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::header::ETAG;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing;
use eventsourcing::{Agent, ServiceError, Standing};
use live::{About, AccessWatch, Broadcaster, Gate, Refused, Subscribed, Topic};
use outline_contract::{
    AddSectionRequest, AddedSectionResponse, AttachRequest, AttachmentDTO, MoveSectionRequest,
    OpenOutlineRequest, RestoreSectionRequest, RetitleSectionRequest, refused,
};
use outline_core::{
    Attachment, Changed, InvalidSectionTitle, Outline, OutlineError, OutlinesCore, OutlinesError,
    Restoration, SectionId, SectionTitle,
};
use serving::Problem;

pub fn router(outlines: OutlinesCore) -> Routes {
    Routes::new()
        .route(
            "/outlines",
            routing::post(open),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}",
            routing::get(find),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections",
            routing::post(add),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections/{section}",
            routing::delete(remove).patch(retitle),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections/{section}/place",
            routing::put(place),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections/{section}/restore",
            routing::post(restore),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections/{section}/promote",
            routing::post(promote),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/sections/{section}/demote",
            routing::post(demote),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/attachments",
            routing::post(attach),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/outlines/{outline}/attachments/{kind}/{attached}",
            routing::delete(detach),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(outlines)
}

async fn open(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Json(request): Json<OpenOutlineRequest>,
) -> Result<Response, Problem> {
    let opened = outlines
        .open(&request.project, &acting)
        .await
        .map_err(problem_of)?;

    Ok(to_response(
        StatusCode::OK,
        &opened.id.to_string(),
        &opened.standing,
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineChanges(pub String);

pub struct OutlinesTopic {
    outlines: OutlinesCore,
    broadcaster: Broadcaster<OutlineChanges>,
}

impl OutlinesTopic {
    pub fn new(outlines: OutlinesCore, broadcaster: Broadcaster<OutlineChanges>) -> Self {
        Self {
            outlines,
            broadcaster,
        }
    }
}

#[async_trait]
impl Topic for OutlinesTopic {
    fn named(&self) -> &'static str {
        "outlines"
    }

    async fn subscribe(&self, agent: &Agent, about: &About) -> Result<Subscribed, Refused> {
        let Some(outline) = about.get("outline") else {
            return Err(Refused::NotThere);
        };
        let hearing = self.broadcaster.hear(OutlineChanges(outline.clone()));
        let admission = live::admitted(
            Arc::new(OutlinesGate(self.outlines.clone())),
            agent,
            outline,
        )
        .await?;
        let standing = self
            .outlines
            .read(outline, agent)
            .await
            .map_err(|failed| refused(&failed))?;

        Ok(Subscribed::hearing(hearing)
            .standing_at(standing.version.count())
            .while_admitted(admission))
    }
}

fn refused(failed: &OutlinesError) -> Refused {
    match failed {
        OutlinesError::InvalidId(_)
        | OutlinesError::ProjectNotThere
        | OutlinesError::Events(ServiceError::NotFound { .. }) => Refused::NotThere,
        _ => Refused::Failed,
    }
}

struct OutlinesGate(OutlinesCore);

#[async_trait]
impl Gate for OutlinesGate {
    async fn admits(
        &self,
        agent: &Agent,
        outline: &str,
    ) -> Result<bool, Box<dyn Error + Send + Sync>> {
        match self.0.read(outline, agent).await {
            Ok(_) => Ok(true),
            Err(failed) => match refused(&failed) {
                Refused::NotThere => Ok(false),
                Refused::Failed => Err(Box::new(failed)),
            },
        }
    }

    async fn watch(&self, outline: &str) -> AccessWatch {
        self.0
            .watch_access(outline)
            .await
            .unwrap_or_else(|_| AccessWatch::still())
    }
}

async fn find(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path(outline): Path<String>,
) -> Result<Response, Problem> {
    let found = outlines.read(&outline, &acting).await.map_err(problem_of)?;

    Ok(to_response(StatusCode::OK, &outline, &found))
}

async fn add(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path(outline): Path<String>,
    headers: HeaderMap,
    Json(request): Json<AddSectionRequest>,
) -> Result<Response, Problem> {
    let added = outlines
        .add(
            &outline,
            to_section(request.under)?,
            to_section(request.after)?,
            to_title(&request.title)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;
    let unchanged = Changed {
        since: added.since,
        version: added.version,
        attachments_changed_in: Vec::new(),
        standing: added.standing,
    };

    Ok((
        StatusCode::CREATED,
        [(ETAG, serving::tag(unchanged.standing.version))],
        Json(AddedSectionResponse {
            section: added.section.to_string(),
            outline: transformer::to_change_dto(&outline, &unchanged),
        }),
    )
        .into_response())
}

async fn retitle(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<RetitleSectionRequest>,
) -> Result<Response, Problem> {
    let changed = outlines
        .retitle(
            &outline,
            section.parse().map_err(invalid_id)?,
            to_title(&request.title)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn place(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<MoveSectionRequest>,
) -> Result<Response, Problem> {
    let changed = outlines
        .place(
            &outline,
            section.parse().map_err(invalid_id)?,
            to_section(request.under)?,
            to_section(request.after)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn promote(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let changed = outlines
        .promote(
            &outline,
            section.parse().map_err(invalid_id)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn demote(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let changed = outlines
        .demote(
            &outline,
            section.parse().map_err(invalid_id)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn remove(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, Problem> {
    let changed = outlines
        .remove(
            &outline,
            section.parse().map_err(invalid_id)?,
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn restore(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, section)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<RestoreSectionRequest>,
) -> Result<Response, Problem> {
    let children = request
        .children
        .iter()
        .map(|child| child.parse().map_err(invalid_id))
        .collect::<Result<Vec<SectionId>, Problem>>()?;
    let restoration = Restoration {
        section: section.parse().map_err(invalid_id)?,
        under: to_section(request.under)?,
        after: to_section(request.after)?,
        title: to_title(&request.title)?,
        children,
        attachments: request.attachments.iter().map(to_attachment).collect(),
    };
    let changed = outlines
        .restore(&outline, restoration, serving::demanded(&headers)?, &acting)
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn attach(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path(outline): Path<String>,
    headers: HeaderMap,
    Json(request): Json<AttachRequest>,
) -> Result<Response, Problem> {
    let changed = outlines
        .attach(
            &outline,
            to_attachment(&request.attachment),
            request.section.parse().map_err(invalid_id)?,
            request.after.as_ref().map(to_attachment),
            serving::demanded(&headers)?,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(to_change_response(&outline, &changed))
}

async fn detach(
    State(outlines): State<OutlinesCore>,
    Extension(acting): Extension<Agent>,
    Path((outline, kind, attached)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, Problem> {
    let attachment = match kind.as_str() {
        "scenes" => Attachment::scene(&attached),
        "ideas" => Attachment::idea(&attached),
        _ => {
            return Err(Problem::not_found(
                refused::NO_SUCH_KIND,
                "an outline holds scenes and ideas, and nothing else",
            ));
        }
    };

    outlines
        .detach(&outline, attachment, serving::demanded(&headers)?, &acting)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_section(given: Option<String>) -> Result<Option<SectionId>, Problem> {
    given
        .map(|given| given.parse().map_err(invalid_id))
        .transpose()
}

fn to_title(given: &str) -> Result<SectionTitle, Problem> {
    SectionTitle::new(given).map_err(to_problem)
}

fn to_response(status: StatusCode, outline: &str, standing: &Standing<Outline>) -> Response {
    (
        status,
        [(ETAG, serving::tag(standing.version))],
        Json(transformer::to_dto(
            outline,
            &standing.state,
            standing.version,
        )),
    )
        .into_response()
}

fn to_change_response(outline: &str, changed: &Changed) -> Response {
    (
        StatusCode::OK,
        [(ETAG, serving::tag(changed.standing.version))],
        Json(transformer::to_change_dto(outline, changed)),
    )
        .into_response()
}

fn to_attachment(dto: &AttachmentDTO) -> Attachment {
    match dto {
        AttachmentDTO::Scene { id } => Attachment::scene(id),
        AttachmentDTO::Idea { id } => Attachment::idea(id),
    }
}

fn to_problem(reason: InvalidSectionTitle) -> Problem {
    match reason {
        InvalidSectionTitle::Blank => Problem::unexpected(reason),
        InvalidSectionTitle::ControlCharacter => {
            Problem::unprocessable(refused::TITLE_CONTROL_CHARACTER, reason)
        }
        InvalidSectionTitle::TooLong { max, actual } => {
            Problem::unprocessable(refused::TITLE_TOO_LONG, reason)
                .with("max", max)
                .with("actual", actual)
        }
    }
}

fn invalid_id(reason: ids::InvalidId) -> Problem {
    problem_of(OutlinesError::InvalidId(reason))
}

fn problem_of(refusal: OutlinesError) -> Problem {
    match refusal {
        OutlinesError::InvalidId(reason) => Problem::rejected(refused::ID_INVALID, reason),
        OutlinesError::Events(events) => Problem::of(&events, |refusal| match refusal {
            OutlineError::NoSuchSection => Problem::not_found(refused::NO_SUCH_SECTION, refusal),
            OutlineError::WouldContainItself => {
                Problem::unprocessable(refused::WOULD_CONTAIN_ITSELF, refusal)
            }
            OutlineError::NoSuchNeighbour => {
                Problem::unprocessable(refused::NO_SUCH_NEIGHBOUR, refusal)
            }
            OutlineError::NotAttached => Problem::not_found(refused::NOT_ATTACHED, refusal),
            OutlineError::AlreadyThere => Problem::unprocessable(refused::ALREADY_THERE, refusal),
            OutlineError::Discarded => Problem::refused(refused::DISCARDED, refusal),
            OutlineError::LimitReached(reached) => {
                Problem::limit_reached(refused::LIMIT_REACHED, reached, reached.most)
            }
            beyond_reach => Problem::unexpected(beyond_reach),
        }),
        OutlinesError::ProjectNotThere => {
            Problem::not_found(serving::NOT_FOUND, OutlinesError::ProjectNotThere)
        }
        OutlinesError::AttachmentNotThere => {
            Problem::not_found(serving::NOT_FOUND, OutlinesError::AttachmentNotThere)
        }
        OutlinesError::NotAnAuthor => {
            Problem::forbidden(refused::NOT_AN_AUTHOR, OutlinesError::NotAnAuthor)
        }
        unserveable => Problem::unexpected(unserveable),
    }
}
