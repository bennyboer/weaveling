use time::OffsetDateTime;

/// What kind of thing lies in a project's trash, which decides which feature restores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(dead_code, reason = "made once T7 lists the trash")]
pub enum TrashedKind {
    Scene,
    Idea,
}

impl TrashedKind {
    pub fn message(self) -> &'static str {
        match self {
            Self::Scene => "trashed-kind-scene",
            Self::Idea => "trashed-kind-idea",
        }
    }
}

/// A scene or an idea in a project's trash: what it was called, who deleted it,
/// and until when it can be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trashed {
    pub kind: TrashedKind,
    pub id: String,
    pub title: String,
    pub deleted_by: String,
    pub until: OffsetDateTime,
}
