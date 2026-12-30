use std::sync::Arc;

use rebuilds_support::{
    FinishRestatedCopiesListener, Rebuild, RebuildLists, RebuildStores, RestatedCopy,
    StartRequestedRebuildsListener,
};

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
    shape: u32,
    rebuilt_by: CopyRebuilders,
}

/// The names of the chore that keeps a copy's rebuild, and of the listeners that start and finish it.
/// Each is unique on the instance, such as `rebuild-guest-lists`, `start-guest-rebuilds` and `finish-guest-rebuilds`.
pub struct CopyRebuilders {
    pub chore: &'static str,
    pub start: &'static str,
    pub finish: &'static str,
}

/// What a feature wires to rebuild its copy: the chore, and the listeners that start and finish a rebuild.
pub struct RebuiltCopy {
    pub chore: RebuildLists,
    pub start: StartRequestedRebuildsListener,
    pub finish: FinishRestatedCopiesListener,
}

impl ProjectCopy {
    /// A copy under its own name, such as `guest-project-names`, rebuilt by the chore and listeners named.
    pub const fn new(named: &'static str, shape: u32, rebuilt_by: CopyRebuilders) -> Self {
        Self {
            named,
            shape,
            rebuilt_by,
        }
    }

    /// The chore that keeps the copy's rebuild in the feature named, and the listeners that start and finish it.
    pub fn rebuilt(self, feature: &'static str, stores: RebuildStores) -> RebuiltCopy {
        self.rebuilt_with(feature, Vec::new(), stores)
    }

    /// The chore that keeps the rebuilds of the copy and of the feature's own lists in the feature named,
    /// and the listeners that start and finish them.
    /// A feature has one such chore, so its own lists are rebuilt by the same one as its copy.
    pub fn rebuilt_with(
        self,
        feature: &'static str,
        lists: Vec<Arc<dyn Rebuild>>,
        stores: RebuildStores,
    ) -> RebuiltCopy {
        let CopyRebuilders {
            chore,
            start,
            finish,
        } = self.rebuilt_by;
        let chore = RebuildLists::of(chore, feature, lists, stores).copying(vec![Arc::new(self)]);

        RebuiltCopy {
            start: chore.on_request(start),
            finish: chore.on_restated(finish),
            chore,
        }
    }
}

impl RestatedCopy for ProjectCopy {
    fn named(&self) -> &'static str {
        self.named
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
