use admitting::Caller::SignedIn;
use admitting::Routes;
use axum::Extension;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing;
use blocks_contract::{
    BlockDTO, BlockRequest, BlockedFromDTO, BlockedSubjectDTO, BlocksDTO, ListedSubjectDTO, refused,
};
use blocks_core::{
    BlockedFrom, BlockedSubject, Blocking, BlocksCore, BlocksError, ListedBlock, ListedSubject,
    ProjectLink,
};
use eventsourcing::Agent;
use serving::Problem;

/// The blocks of the account signed in: listed, made and lifted.
pub fn router(blocks: BlocksCore) -> Routes {
    Routes::new()
        .route("/blocks", routing::get(listed).post(block), &[SignedIn])
        .route("/blocks/{block}", routing::delete(lift), &[SignedIn])
        .with_state(blocks)
}

async fn listed(
    State(blocks): State<BlocksCore>,
    Extension(acting): Extension<Agent>,
) -> Result<Json<BlocksDTO>, Problem> {
    let listed = blocks.blocks_of(&acting).await.map_err(problem_of)?;

    Ok(Json(BlocksDTO {
        blocks: listed.into_iter().map(crate::to_dto).collect(),
    }))
}

/// Blocks what is asked for: `201` where asking made it, `200` where it was active already.
async fn block(
    State(blocks): State<BlocksCore>,
    Extension(acting): Extension<Agent>,
    Json(asked): Json<BlockRequest>,
) -> Result<Response, Problem> {
    let subject = match asked.subject {
        BlockedSubjectDTO::Project(project) => BlockedSubject::Project(ProjectLink::from(project)),
    };
    let from = match asked.from {
        BlockedFromDTO::Inviting => BlockedFrom::Inviting,
    };
    let (status, block) = match blocks
        .block(subject, from, &acting)
        .await
        .map_err(problem_of)?
    {
        Blocking::Made(block) => (StatusCode::CREATED, block),
        Blocking::Found(block) => (StatusCode::OK, block),
    };

    Ok((status, Json(crate::to_dto(block))).into_response())
}

async fn lift(
    State(blocks): State<BlocksCore>,
    Extension(acting): Extension<Agent>,
    Path(block): Path<String>,
) -> Result<StatusCode, Problem> {
    blocks.lift(&block, &acting).await.map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_dto(block: ListedBlock) -> BlockDTO {
    BlockDTO {
        id: block.id.to_string(),
        subject: match block.subject {
            ListedSubject::Project { id, name } => ListedSubjectDTO::Project {
                id: id.to_string(),
                name,
            },
        },
        from: match block.from {
            BlockedFrom::Inviting => BlockedFromDTO::Inviting,
        },
    }
}

fn problem_of(refusal: BlocksError) -> Problem {
    match refusal {
        BlocksError::ProjectNotThere | BlocksError::BlockNotThere => {
            Problem::not_found(serving::NOT_FOUND, refusal)
        }
        BlocksError::NoAccount => Problem::forbidden(refused::FOR_ACCOUNTS, refusal),
        unserveable => Problem::unexpected(unserveable),
    }
}
