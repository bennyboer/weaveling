use appearances_contract::PlaceDTO;

use crate::appearances::model::Place;
use crate::http;
use crate::http::ApiError;
use crate::ideas::model::IdeaId;

const APPEARANCES: &str = "/api/appearances";
const SUBJECT: &str = "appearances";

pub async fn of(idea: &IdeaId) -> Result<Vec<Place>, ApiError> {
    let places: Vec<PlaceDTO> = http::got(&format!("{APPEARANCES}?idea={idea}"), SUBJECT).await?;

    Ok(places
        .into_iter()
        .map(crate::appearances::model::to_place)
        .collect())
}
