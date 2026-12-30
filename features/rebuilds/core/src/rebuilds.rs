use std::sync::Arc;

use access::AccessAuthorizer;
use authorizing::Authorizer;
use clock::Clock;
use eventsourcing::Agent;
use rebuilds_support::{ListRebuildDTO, RebuildRequestDTO, Standing, StartedBy};
use time::{Duration, OffsetDateTime};
use transactions::{Transaction, Transactions};

use crate::asking::AskingForRebuilds;
use crate::catalog::RebuildCatalog;
use crate::error::RebuildsError;

/// How long a rebuild may run without moving on before it counts as stuck.
pub const STUCK_AFTER: Duration = Duration::minutes(10);

/// What the rebuilds keep of their own: how each list's rebuild stands, the transactions it is written in,
/// and how a feature is asked to rebuild one of its lists.
pub struct RebuildsStores {
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn RebuildCatalog>,
    pub asking: Arc<dyn AskingForRebuilds>,
}

/// How the rebuild of one list stands, and whether it is stuck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rebuild {
    pub rebuild: ListRebuildDTO,
    pub stuck: bool,
}

impl Rebuild {
    fn as_of(rebuild: ListRebuildDTO, now: OffsetDateTime) -> Self {
        let stuck = crate::rebuilds::is_stuck(&rebuild, now);

        Self { rebuild, stuck }
    }
}

/// Whether a rebuild runs but has not moved on for `STUCK_AFTER`.
fn is_stuck(rebuild: &ListRebuildDTO, now: OffsetDateTime) -> bool {
    rebuild.standing == Standing::Running
        && rebuild
            .moved_at
            .or(rebuild.started_at)
            .is_some_and(|moved_at| now - moved_at >= STUCK_AFTER)
}

/// Refuses a list whose rebuild walks already.
fn assert_not_walked_already(rebuild: &ListRebuildDTO) -> Result<(), RebuildsError> {
    if rebuild.standing == Standing::Running {
        return Err(RebuildsError::AlreadyRunning);
    }

    Ok(())
}

#[derive(Clone)]
pub struct RebuildsCore {
    pub(crate) transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn RebuildCatalog>,
    asking: Arc<dyn AskingForRebuilds>,
    pub(crate) access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl RebuildsCore {
    pub fn new(
        stores: RebuildsStores,
        access: AccessAuthorizer,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let RebuildsStores {
            transactions,
            catalog,
            asking,
        } = stores;

        Self {
            transactions,
            catalog,
            asking,
            access,
            authorizer,
            clock,
        }
    }

    /// How the rebuild of every list stands, by the feature that keeps it.
    pub async fn all(&self, agent: &Agent) -> Result<Vec<Rebuild>, RebuildsError> {
        self.assert_operator(agent).await?;
        let now = self.clock.now();

        Ok(self
            .catalog
            .all()
            .await?
            .into_iter()
            .map(|rebuild| Rebuild::as_of(rebuild, now))
            .collect())
    }

    /// How many lists are rebuilt now or wait to be.
    pub async fn running(&self, agent: &Agent) -> Result<u64, RebuildsError> {
        self.assert_operator(agent).await?;

        Ok(self.catalog.running().await?)
    }

    /// Keeps how a list's rebuild stands, as its feature told it; a change older than the one kept changes nothing.
    pub async fn keep(
        &self,
        within: Option<&mut Transaction>,
        rebuild: &ListRebuildDTO,
    ) -> Result<(), RebuildsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog.keep(transaction, rebuild).await?;

            Ok::<_, RebuildsError>(())
        })
    }

    /// Asks the feature keeping a list to rebuild it from the start.
    /// A list no feature told of, or one being walked already, is refused.
    /// A copy waiting for its owner may be asked for again, so it asks the owner once more.
    /// The feature starts it when it hears the request, so the list is told running a moment later.
    pub async fn rebuild(&self, list: &str, agent: &Agent) -> Result<(), RebuildsError> {
        self.assert_operator(agent).await?;
        let rebuild = self
            .catalog
            .of(list)
            .await?
            .ok_or(RebuildsError::UnknownList)?;
        crate::rebuilds::assert_not_walked_already(&rebuild)?;
        let request = RebuildRequestDTO {
            list: rebuild.list,
            by: StartedBy::Operator {
                account: agent
                    .account()
                    .map_or_else(|| agent.to_string(), ToString::to_string),
            },
            requested_at: self.clock.now(),
        };

        transactions::joining!(&*self.transactions, None, |transaction| {
            self.asking.ask(transaction, &request).await?;

            Ok::<_, RebuildsError>(())
        })
    }

    /// Whether the agent may see the rebuilds: an operator, or anyone where there are no accounts.
    pub async fn may_follow(&self, agent: &Agent) -> Result<bool, RebuildsError> {
        Ok(self.authorizer.operates(agent).await?)
    }

    /// Refuses unless the agent may see and start the rebuilds.
    async fn assert_operator(&self, agent: &Agent) -> Result<(), RebuildsError> {
        if !self.may_follow(agent).await? {
            return Err(RebuildsError::NotAnOperator);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(minutes: i64) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::minutes(minutes)
    }

    fn running(moved_at: Option<OffsetDateTime>) -> ListRebuildDTO {
        ListRebuildDTO {
            list: "scene-catalog".to_owned(),
            listeners: vec!["catalogue-scene".to_owned()],
            feature: "scenes".to_owned(),
            shape_kept: Some(1),
            shape_wanted: 2,
            standing: Standing::Running,
            started_at: Some(at(0)),
            started_by: StartedBy::Automatically,
            finished_at: None,
            moved_at,
            done: 10,
            about: 100,
            failed: Vec::new(),
            failures: 0,
            changes: 1,
        }
    }

    #[test]
    fn a_rebuild_that_has_not_moved_on_for_ten_minutes_is_stuck() {
        // given: a rebuild that last moved on at minute 5
        let rebuild = running(Some(at(5)));

        // expect: it is not stuck nine minutes later
        assert!(!is_stuck(&rebuild, at(14)));
        // and: it is ten minutes later
        assert!(is_stuck(&rebuild, at(15)));
    }

    #[test]
    fn a_rebuild_that_never_moved_on_counts_from_when_it_started() {
        // expect: one started at minute 0 that never moved on is stuck at minute 10
        assert!(is_stuck(&running(None), at(10)));
    }

    #[test]
    fn only_a_running_rebuild_can_be_stuck() {
        // given: a list up to date, and one waiting for a restatement, both long untouched
        let up_to_date = ListRebuildDTO {
            standing: Standing::UpToDate,
            ..running(Some(at(0)))
        };
        let waiting = ListRebuildDTO {
            standing: Standing::Waiting {
                owner: "projects".to_owned(),
            },
            ..running(Some(at(0)))
        };

        // expect: neither is stuck
        assert!(!is_stuck(&up_to_date, at(60)));
        assert!(!is_stuck(&waiting, at(60)));
    }
}
