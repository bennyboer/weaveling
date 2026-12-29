use ideas_contract::IdeaEventDTO;

use crate::projects::model::ProjectId;
use crate::shared::networking::working_copy::{Awaited, Heard, Told};
use crate::speech;
use live_contract::FrameDTO;

crate::shared::ids::id! {
    /// Names an idea.
    IdeaId
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Idea {
    pub id: IdeaId,
    pub version: u64,
    pub project: ProjectId,
    pub title: String,
}

impl Idea {
    pub fn shown_as(&self) -> String {
        if self.title.is_empty() {
            speech::say("untitled")
        } else {
            self.title.clone()
        }
    }
}

/// Returns what the ideas must contain after a change to one idea, as reported by the server.
/// A new reading of the ideas is used only once it contains this.
pub fn awaited(told: &FrameDTO) -> Option<Awaited<IdeaId>> {
    let id = IdeaId::from(told.of.clone()?);

    Some(
        match serde_json::from_value::<IdeaEventDTO>(told.event.clone()).ok()? {
            IdeaEventDTO::Discarded | IdeaEventDTO::Trashed { .. } => Awaited::Gone(id),
            _ => Awaited::Held {
                id,
                at_least: told.version,
            },
        },
    )
}

/// What an event does to one idea, held or not: a capture is the idea at its first version,
/// a retitle changes the idea held, and a discard or a trashing lets it go.
/// A restored idea is not told whole, so the ideas are read again to hold it.
pub fn changed_by(held: Option<&Idea>, heard: Heard<IdeaId, IdeaEventDTO>) -> Option<Told<Idea>> {
    let Some(held) = held else {
        return match heard.event {
            IdeaEventDTO::Captured { project, title } => (heard.version == 1).then(|| {
                Told::Changed(Idea {
                    id: heard.of,
                    version: heard.version,
                    project: ProjectId::from(project),
                    title,
                })
            }),
            IdeaEventDTO::Discarded | IdeaEventDTO::Trashed { .. } => Some(Told::Gone),
            IdeaEventDTO::Retitled { .. } | IdeaEventDTO::Restored => None,
        };
    };
    match heard.event {
        IdeaEventDTO::Retitled { title } => Some(Told::Changed(Idea {
            title,
            version: heard.version,
            ..held.clone()
        })),
        IdeaEventDTO::Discarded | IdeaEventDTO::Trashed { .. } => Some(Told::Gone),
        IdeaEventDTO::Captured { .. } | IdeaEventDTO::Restored => None,
    }
}
