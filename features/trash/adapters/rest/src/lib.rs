use admission::Caller::SignedIn;
use admission::{RouteOptions, Routes, TimeLimit};
use axum::extract::{Query, State};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::Agent;
use serde::Deserialize;
use serving::Problem;
use trash_contract::{PAGE, TrashPageDTO, TrashedCommentDTO, TrashedDTO, refused};
use trash_core::{After, Listed, TrashCore, TrashError};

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
    after: Option<String>,
}

async fn in_project(
    State(trash): State<TrashCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InProject>,
) -> Result<Json<TrashPageDTO>, Problem> {
    let mut listed = trash
        .in_project(&asked.project, asked.after.as_deref(), PAGE + 1, &agent)
        .await
        .map_err(|refusal| match refusal {
            TrashError::ProjectNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
            TrashError::NotAnAuthor => Problem::forbidden(refused::NOT_AN_AUTHOR, refusal),
            TrashError::AfterInvalid(reason) => Problem::rejected(refused::AFTER_INVALID, reason),
            beyond_reach => Problem::unexpected(beyond_reach),
        })?;

    let more = listed.len() > PAGE;
    listed.truncate(PAGE);

    Ok(Json(TrashPageDTO {
        next: more
            .then(|| listed.last().map(|last| After::of(last).to_string()))
            .flatten(),
        trashed: listed.iter().map(to_dto).collect(),
    }))
}

fn to_dto(listed: &Listed) -> TrashedDTO {
    TrashedDTO {
        kind: listed.kind.as_str().to_owned(),
        id: listed.id.clone(),
        title: listed.title.clone(),
        deleted_by: listed.deleted_by.as_ref().map(ToString::to_string),
        until: clock::text::serialize(listed.until),
        comment: listed.comment.as_ref().map(|comment| TrashedCommentDTO {
            reading_copy: comment.reading_copy.clone(),
            reply: comment.reply,
            replies: comment.replies,
            private: comment.private,
        }),
    }
}
