use clock::text;
use rebuilds_contract::{RebuildDTO, RebuildStandingDTO, RebuildStartedByDTO};
use rebuilds_core::Rebuild;
use rebuilds_support::{Standing, StartedBy};

pub(crate) fn to_dto(rebuild: Rebuild) -> RebuildDTO {
    let Rebuild { rebuild, stuck } = rebuild;

    RebuildDTO {
        list: rebuild.list,
        feature: rebuild.feature,
        shape_kept: rebuild.shape_kept,
        shape_wanted: rebuild.shape_wanted,
        standing: match rebuild.standing {
            Standing::UpToDate => RebuildStandingDTO::UpToDate,
            Standing::Running => RebuildStandingDTO::Running,
            Standing::Waiting { owner } => RebuildStandingDTO::Waiting { owner },
        },
        started_at: rebuild.started_at.map(text::serialize),
        started_by: match rebuild.started_by {
            StartedBy::Nobody => RebuildStartedByDTO::Nobody,
            StartedBy::Automatically => RebuildStartedByDTO::Automatically,
            StartedBy::Operator { account } => RebuildStartedByDTO::Operator { account },
        },
        finished_at: rebuild.finished_at.map(text::serialize),
        done: rebuild.done,
        about: rebuild.about,
        failed: rebuild.failed,
        failures: rebuild.failures,
        stuck,
    }
}
