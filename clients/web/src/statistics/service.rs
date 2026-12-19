use statistics_contract::WordCountDTO;

use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::statistics::model::SceneWordCount;

const WORD_COUNTS: &str = "/api/statistics/word-counts";
const SUBJECT: &str = "word-counts";

pub async fn word_counts(project: &ProjectId) -> Result<Vec<SceneWordCount>, ApiError> {
    let counted: Vec<WordCountDTO> =
        http::got(&format!("{WORD_COUNTS}?project={project}"), SUBJECT).await?;

    Ok(counted
        .into_iter()
        .map(crate::statistics::model::to_scene_word_count)
        .collect())
}
