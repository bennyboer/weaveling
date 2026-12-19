use appearances_contract::PlaceDTO;

use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Scene(SceneId),
    Section(SectionId),
}

pub fn to_place(dto: PlaceDTO) -> Place {
    match dto {
        PlaceDTO::Scene { id } => Place::Scene(SceneId::from(id)),
        PlaceDTO::Section { id } => Place::Section(SectionId::from(id)),
    }
}
