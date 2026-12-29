use rebuilds_contract::{
    RebuildDTO, RebuildStandingDTO, RebuildStartedByDTO, RebuildsDTO, RebuildsSummaryDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::rebuilds::model::{Rebuild, RebuildsSummary, Standing, StartedBy};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const REBUILDS: &str = "/api/rebuilds";
const SUBJECT: &str = "rebuild";

/// How the rebuild of every list stands.
pub async fn rebuilds() -> Result<Vec<Rebuild>, ApiError> {
    let rebuilds: RebuildsDTO = http::got(REBUILDS, SUBJECT).await?;

    rebuilds
        .lists
        .into_iter()
        .map(crate::rebuilds::service::to_rebuild)
        .collect()
}

/// How many lists are rebuilt now.
pub async fn summary() -> Result<RebuildsSummary, ApiError> {
    let summary: RebuildsSummaryDTO = http::got(&format!("{REBUILDS}/summary"), SUBJECT).await?;

    Ok(RebuildsSummary {
        running: usize::try_from(summary.running).unwrap_or(usize::MAX),
    })
}

/// Asks for one list to be rebuilt from the start.
pub async fn rebuild(list: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{REBUILDS}/{list}"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

fn to_rebuild(dto: RebuildDTO) -> Result<Rebuild, ApiError> {
    Ok(Rebuild {
        list: dto.list,
        feature: dto.feature,
        shape_kept: dto.shape_kept,
        shape_wanted: dto.shape_wanted,
        standing: match dto.standing {
            RebuildStandingDTO::UpToDate => Standing::UpToDate,
            RebuildStandingDTO::Running => Standing::Running,
            RebuildStandingDTO::Waiting { owner } => Standing::Waiting { owner },
        },
        started_at: crate::rebuilds::service::moment(dto.started_at)?,
        started_by: match dto.started_by {
            RebuildStartedByDTO::Nobody => StartedBy::Nobody,
            RebuildStartedByDTO::Automatically => StartedBy::Automatically,
            RebuildStartedByDTO::Operator { account } => StartedBy::Operator(account),
        },
        finished_at: crate::rebuilds::service::moment(dto.finished_at)?,
        done: dto.done,
        about: dto.about,
        failed: dto.failed,
        failures: dto.failures,
        stuck: dto.stuck,
    })
}

fn moment(told: Option<String>) -> Result<Option<OffsetDateTime>, ApiError> {
    told.map(|told| OffsetDateTime::parse(&told, &Rfc3339).map_err(|_| ApiError::Unexpected))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rebuild_is_taken_as_the_server_tells_it() {
        // given: a rebuild started by an operator, waiting for its owner
        let dto = RebuildDTO {
            list: "scene-catalog".to_owned(),
            feature: "scenes".to_owned(),
            shape_kept: Some(3),
            shape_wanted: 4,
            standing: RebuildStandingDTO::Waiting {
                owner: "projects".to_owned(),
            },
            started_at: Some("2026-12-30T10:02:00Z".to_owned()),
            started_by: RebuildStartedByDTO::Operator {
                account: "account_1".to_owned(),
            },
            finished_at: None,
            done: 12,
            about: 40,
            failed: vec!["scene_1".to_owned()],
            failures: 1,
            stuck: false,
        };

        // when: it is taken
        let rebuild = to_rebuild(dto).expect("a rebuild");

        // then: how it stands and who started it are kept
        assert_eq!(
            rebuild.standing,
            Standing::Waiting {
                owner: "projects".to_owned()
            }
        );
        assert_eq!(
            rebuild.started_by,
            StartedBy::Operator("account_1".to_owned())
        );
        // and: when it started is read
        assert_eq!(
            rebuild.started_at,
            Some(time::macros::datetime!(2026-12-30 10:02 UTC))
        );
    }

    #[test]
    fn a_moment_the_server_tells_badly_is_unexpected() {
        // expect: a moment that is not a moment fails
        assert!(moment(Some("yesterday".to_owned())).is_err());
    }
}
