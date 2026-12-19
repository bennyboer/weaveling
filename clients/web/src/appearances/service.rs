use appearances_contract::PlaceDTO;

use crate::appearances::model::Place;
use crate::ideas::model::IdeaId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;

const APPEARANCES: &str = "/api/appearances";
const SUBJECT: &str = "appearances";

pub async fn of(idea: &IdeaId) -> Result<Vec<Place>, ApiError> {
    let places: Vec<PlaceDTO> = http::got(&format!("{APPEARANCES}?idea={idea}"), SUBJECT).await?;

    Ok(places
        .into_iter()
        .map(crate::appearances::model::to_place)
        .collect())
}
