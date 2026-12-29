use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use axum::extract::{Query, State};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use serde::Deserialize;
use serving::Problem;
use trash_contract::{TrashedDTO, refused};
use trash_core::{Listed, TrashCore, TrashError};

pub fn router(trash: TrashCore) -> Routes {
    Routes::new()
        .route(
            "/trash",
            routing::get(in_project),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(trash)
}

#[derive(Deserialize)]
struct InProject {
    project: String,
}

async fn in_project(
    State(trash): State<TrashCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InProject>,
) -> Result<Json<Vec<TrashedDTO>>, Problem> {
    let listed =
        trash
            .in_project(&asked.project, &agent)
            .await
            .map_err(|refusal| match refusal {
                TrashError::ProjectNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
                TrashError::NotAnAuthor => Problem::forbidden(refused::NOT_AN_AUTHOR, refusal),
                beyond_reach => Problem::unexpected(beyond_reach),
            })?;

    Ok(Json(listed.iter().map(to_dto).collect()))
}

fn to_dto(listed: &Listed) -> TrashedDTO {
    TrashedDTO {
        kind: listed.kind.as_str().to_owned(),
        id: listed.id.clone(),
        title: listed.title.clone(),
        deleted_by: listed.deleted_by.clone(),
        until: clock::text::serialize(listed.until),
    }
}
