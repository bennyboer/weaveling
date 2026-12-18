use std::fmt::{self, Display, Formatter};

use ideas_contract::IdeaEventDTO;

use crate::projects::model::ProjectId;
use crate::speech;
use crate::working_copy::{Awaited, Heard, Told};
use live_contract::FrameDTO;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdeaId(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Idea {
    pub id: IdeaId,
    pub version: u64,
    pub project: ProjectId,
    pub title: String,
}

impl From<String> for IdeaId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl Display for IdeaId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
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
            IdeaEventDTO::Discarded => Awaited::Gone(id),
            _ => Awaited::Held {
                id,
                at_least: told.version,
            },
        },
    )
}

/// What an event does to one idea, held or not: a capture is the idea at its first version,
/// a retitle changes the idea held, and a discard lets it go.
pub fn changed_by(held: Option<&Idea>, heard: Heard<IdeaId, IdeaEventDTO>) -> Option<Told<Idea>> {
    let Some(held) = held else {
        return match heard.event {
            IdeaEventDTO::Captured { project, title } if heard.version == 1 => {
                Some(Told::Changed(Idea {
                    id: heard.of,
                    version: heard.version,
                    project: ProjectId::from(project),
                    title,
                }))
            }
            IdeaEventDTO::Discarded => Some(Told::Gone),
            _ => None,
        };
    };
    match heard.event {
        IdeaEventDTO::Retitled { title } => Some(Told::Changed(Idea {
            title,
            version: heard.version,
            ..held.clone()
        })),
        IdeaEventDTO::Discarded => Some(Told::Gone),
        IdeaEventDTO::Captured { .. } => None,
    }
}
