use admission::Caller::{Anyone, SignedIn};
use admission::{RouteOptions, Routes, TimeLimit};
use axum::Extension;
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing;
use blocks_contract::{
    AddressLinkRequest, AddressTokenRequest, BlockDTO, BlockRequest, BlockedFromDTO,
    BlockedSubjectDTO, BlocksDTO, ListedSubjectDTO, refused,
};
use blocks_core::{
    BlockedFrom, BlockedSubject, Blocking, BlocksCore, BlocksError, ListedBlock, ListedSubject,
    ProjectLink,
};
use eventsourcing::Agent;
use serving::Problem;
use speech::Language;

/// The blocks of the account signed in: listed, made and lifted.
/// And for anyone, those of an address: a link to them mailed to it, and through that link listed and lifted.
pub fn router(blocks: BlocksCore) -> Routes {
    Routes::new()
        .route(
            "/blocks",
            routing::get(listed).post(block),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/{block}",
            routing::delete(lift),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/address/link",
            routing::post(mail_address_link),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/address",
            routing::get(listed_for_address),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/unsubscribe",
            routing::post(unsubscribe),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/resubscribe",
            routing::post(resubscribe),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/blocks/address/{block}",
            routing::delete(lift_for_address),
            RouteOptions {
                admitted: &[Anyone],
                limit: TimeLimit::default(),
            },
        )
        .with_state(blocks)
}

/// Mails a link to what the address blocks, in the language asked for, answering alike whatever the address,
/// so the answer tells nobody whether it blocks anything.
async fn mail_address_link(
    State(blocks): State<BlocksCore>,
    Json(asked): Json<AddressLinkRequest>,
) -> Result<StatusCode, Problem> {
    let language = asked
        .language
        .as_deref()
        .and_then(Language::told)
        .unwrap_or_default();
    blocks
        .ask_address_link(&asked.email, language)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::ACCEPTED)
}

/// The blocks of the address the link's token stands for.
async fn listed_for_address(
    State(blocks): State<BlocksCore>,
    Query(link): Query<AddressTokenRequest>,
) -> Result<Json<BlocksDTO>, Problem> {
    let listed = blocks
        .blocks_of_address(&link.token)
        .await
        .map_err(problem_of)?;

    Ok(Json(BlocksDTO {
        blocks: listed.into_iter().map(crate::to_dto).collect(),
    }))
}

/// Stops every mail to the address the token stands for, for the page an unsubscribe link leads to,
/// and for a mail program with one click (RFC 8058): the token comes in the address, and any body is ignored.
async fn unsubscribe(
    State(blocks): State<BlocksCore>,
    Query(link): Query<AddressTokenRequest>,
) -> Result<StatusCode, Problem> {
    blocks
        .block_mailing_by_link(&link.token)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Mails the address the token stands for again.
async fn resubscribe(
    State(blocks): State<BlocksCore>,
    Query(link): Query<AddressTokenRequest>,
) -> Result<StatusCode, Problem> {
    blocks
        .lift_mailing_block_by_link(&link.token)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

/// Lifts a block of the address the link's token stands for; anyone else's is not there for it.
async fn lift_for_address(
    State(blocks): State<BlocksCore>,
    Path(block): Path<String>,
    Query(link): Query<AddressTokenRequest>,
) -> Result<StatusCode, Problem> {
    blocks
        .lift_for_address(&link.token, &block)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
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
        BlockedSubjectDTO::Instance => BlockedSubject::Instance,
    };
    let from = match asked.from {
        BlockedFromDTO::Inviting => BlockedFrom::Inviting,
        BlockedFromDTO::Mailing => BlockedFrom::Mailing,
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
            ListedSubject::Instance => ListedSubjectDTO::Instance,
        },
        from: match block.from {
            BlockedFrom::Inviting => BlockedFromDTO::Inviting,
            BlockedFrom::Mailing => BlockedFromDTO::Mailing,
        },
    }
}

fn problem_of(refusal: BlocksError) -> Problem {
    match refusal {
        BlocksError::ProjectNotThere | BlocksError::BlockNotThere | BlocksError::LinkNowhere => {
            Problem::not_found(serving::NOT_FOUND, refusal)
        }
        BlocksError::NoAccount => Problem::forbidden(refused::FOR_ACCOUNTS, refusal),
        BlocksError::NotBlockable => Problem::unprocessable(refused::NOT_BLOCKABLE, refusal),
        BlocksError::AddressUnreadable => Problem::unprocessable(refused::EMAIL_INVALID, refusal),
        BlocksError::TriesHeldBack { wait } => {
            Problem::waiting(refused::TRIES_HELD_BACK, refusal, wait)
        }
        unserveable => Problem::unexpected(unserveable),
    }
}
