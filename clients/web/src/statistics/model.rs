use statistics_contract::WordCountDTO;

use crate::scenes::model::SceneId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneWordCount {
    pub scene: SceneId,
    pub words: usize,
}

pub fn to_scene_word_count(dto: WordCountDTO) -> SceneWordCount {
    SceneWordCount {
        scene: SceneId::from(dto.scene),
        words: dto.words as usize,
    }
}
