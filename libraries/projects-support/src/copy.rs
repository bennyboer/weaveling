use rebuilds_support::RestatedCopy;

/// The feature that owns the projects, and tells every project again when a copy asks.
pub const OWNER: &str = "projects";

/// The projects' list that tells every project again, on `state.project.restated`.
pub const RESTATEMENT: &str = "project-restatement";

/// What a feature keeps of the projects, as a list of its own that the projects rebuild.
///
/// The feature cannot read the projects' streams, so the projects tell every project again.
/// Its listeners hear that as they hear any other change, and keep it like one.
pub struct ProjectCopy {
    named: &'static str,
    listeners: &'static [&'static str],
    shape: u32,
}

impl ProjectCopy {
    /// A copy under its own name, such as `guest-project-names`, kept by the listeners named.
    pub const fn new(named: &'static str, listeners: &'static [&'static str], shape: u32) -> Self {
        Self {
            named,
            listeners,
            shape,
        }
    }
}

impl RestatedCopy for ProjectCopy {
    fn named(&self) -> &'static str {
        self.named
    }

    fn listeners(&self) -> &'static [&'static str] {
        self.listeners
    }

    fn shape(&self) -> u32 {
        self.shape
    }

    fn owner(&self) -> &'static str {
        OWNER
    }

    fn restatement(&self) -> &'static str {
        RESTATEMENT
    }
}
