use boards_contract::{
    BoardDTO, OpenBoardRequest, PinIdeaRequest, PositionedIdeaDTO, ReshapeIdeaRequest, SizeDTO,
    SpotDTO,
};

use crate::boards::model::{Board, BoardId, Placement, PositionedIdea, Size, Spot};
use crate::ideas::model::IdeaId;
use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const BOARDS: &str = "/api/boards";
const SUBJECT: &str = "board";
const OPENED_IN: &str = "project";

pub async fn open(project: &ProjectId) -> Result<Board, ApiError> {
    let payload = OpenBoardRequest {
        project: project.to_string(),
    };
    let response = http::sent_with(Request::post(BOARDS), &payload).await?;

    let found: BoardDTO = http::parsed(response, OPENED_IN).await?;

    Ok(crate::boards::service::to_board(found))
}

pub async fn pin(
    board: &BoardId,
    idea: &IdeaId,
    at: Placement,
    on: u64,
) -> Result<Board, ApiError> {
    let payload = PinIdeaRequest {
        idea: idea.to_string(),
        spot: to_spot_dto(at.spot),
        size: to_size_dto(at.size),
    };
    let response = http::sent_with(
        http::made_on(Request::post(&format!("{BOARDS}/{board}/ideas")), on),
        &payload,
    )
    .await?;

    let found: BoardDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::boards::service::to_board(found))
}

/// An idea pinned on a board, moved, resized or both, on the version of the board it is sent on.
pub struct Reshaping<'a> {
    pub board: &'a BoardId,
    pub idea: &'a IdeaId,
    pub to: Option<Spot>,
    pub size: Option<Size>,
    pub on: u64,
}

pub async fn reshape(reshaping: Reshaping<'_>) -> Result<Board, ApiError> {
    let Reshaping {
        board,
        idea,
        to,
        size,
        on,
    } = reshaping;
    let payload = ReshapeIdeaRequest {
        spot: to.map(to_spot_dto),
        size: size.map(to_size_dto),
    };
    let response = http::sent_with(
        http::made_on(
            Request::patch(&format!("{BOARDS}/{board}/ideas/{idea}")),
            on,
        ),
        &payload,
    )
    .await?;

    let found: BoardDTO = http::parsed(response, SUBJECT).await?;

    Ok(crate::boards::service::to_board(found))
}

pub async fn unpin(board: &BoardId, idea: &IdeaId, on: u64) -> Result<(), ApiError> {
    let response = http::sent(http::made_on(
        Request::delete(&format!("{BOARDS}/{board}/ideas/{idea}")),
        on,
    ))
    .await?;

    if response.ok() {
        return Ok(());
    }

    match response.status() {
        412 => Err(ApiError::Outdated(SUBJECT)),
        _ => Err(ApiError::Unexpected),
    }
}

fn to_board(dto: BoardDTO) -> Board {
    Board {
        id: BoardId::from(dto.id),
        version: dto.version,
        ideas: dto
            .ideas
            .into_iter()
            .map(crate::boards::service::to_positioned_idea)
            .collect(),
    }
}

fn to_positioned_idea(dto: PositionedIdeaDTO) -> PositionedIdea {
    PositionedIdea {
        idea: IdeaId::from(dto.idea),
        spot: crate::boards::model::to_spot(dto.spot),
        size: crate::boards::model::to_size(dto.size),
    }
}

fn to_spot_dto(at: Spot) -> SpotDTO {
    SpotDTO { x: at.x, y: at.y }
}

fn to_size_dto(size: Size) -> SizeDTO {
    SizeDTO {
        width: size.width,
        height: size.height,
    }
}
