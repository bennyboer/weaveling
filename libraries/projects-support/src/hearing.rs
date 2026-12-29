use std::error::Error;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::Version;
use time::OffsetDateTime;
use transactions::{Failure, LostRace, Transaction, Transactions};

use crate::{KnownProjects, ProjectsError};

/// What a feature's core hears from the projects.
///
/// A feature's listener of the projects calls these methods.
/// This way every feature hears the projects in the same way.
#[async_trait]
pub trait HearsProjects: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// Keeps the name a project goes by as of a version of it.
    async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Keeps whether a project is in the trash as of a version of it.
    async fn remember_project_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Forgets what is kept of a project that was deleted at a time.
    async fn forget_project(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), Self::Refused>;
}

/// A feature's core that keeps what it heard of the projects.
///
/// It hands over where it keeps the projects and its transactions.
/// Then it hears every project through them in the same way, so no core writes the hearing again.
pub trait KeepsProjects: Send + Sync {
    /// The core's own refusal, which a failure of the projects or of a transaction becomes.
    type Refused: Error + From<ProjectsError> + From<Failure> + LostRace + Send + Sync + 'static;

    fn kept_projects(&self) -> &dyn KnownProjects;

    fn transactions(&self) -> &dyn Transactions;

    /// The core's clock, which dates a tombstone when a deletion is heard later than it happened.
    fn clock(&self) -> &dyn Clock;
}

#[async_trait]
impl<T: KeepsProjects> HearsProjects for T {
    type Refused = T::Refused;

    /// Keeps the name a project goes by, unless a newer one is kept or the project is deleted.
    async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_projects()
                .remember_name(transaction, project, name, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Keeps whether a project is in the trash, unless a newer state is kept or the project is deleted.
    async fn remember_project_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        in_the_trash: bool,
        version: Version,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_projects()
                .remember_trash(transaction, project, in_the_trash, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Forgets a deleted project, and lays a tombstone at the time it was deleted, or when it is heard if that is later.
    /// So a deletion heard long after it happened keeps its tombstone as long as any other.
    async fn forget_project(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_projects()
                .forget(transaction, project, at.max(self.clock().now()))
                .await?;

            Ok::<_, T::Refused>(())
        })
    }
}

#[cfg(test)]
mod tests {
    use clock::FixedClock;
    use thiserror::Error;
    use time::Duration;
    use tombstones::Tombstones;
    use transactions::InMemoryTransactions;

    use tombstones::InMemoryTombstones;

    use super::*;
    use crate::InMemoryKnownProjects;

    #[derive(Debug, Error)]
    enum Refused {
        #[error("the projects failed")]
        Projects(#[from] ProjectsError),
        #[error("the transaction failed")]
        Transaction(#[from] Failure),
    }

    impl LostRace for Refused {
        fn lost_race(&self) -> bool {
            matches!(self, Refused::Transaction(failure) if failure.lost_race())
        }
    }

    struct Core {
        projects: InMemoryKnownProjects,
        tombstones: InMemoryTombstones,
        transactions: InMemoryTransactions,
        clock: FixedClock,
    }

    impl KeepsProjects for Core {
        type Refused = Refused;

        fn kept_projects(&self) -> &dyn KnownProjects {
            &self.projects
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        fn clock(&self) -> &dyn Clock {
            &self.clock
        }
    }

    async fn forgotten_before(core: &Core, before: OffsetDateTime) -> u64 {
        let mut transaction = core
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        let forgotten = core
            .tombstones
            .forget_laid_before(&mut transaction, before, 10)
            .await
            .expect("forgetting should succeed");
        transaction
            .finish()
            .await
            .expect("finishing should succeed");

        forgotten
    }

    #[tokio::test]
    async fn a_deletion_heard_long_after_it_happened_lays_its_tombstone_when_it_is_heard() {
        // given: a core whose clock reads a day after the deletion happened
        let deleted_at = clock::at(1_000);
        let heard_at = deleted_at + Duration::days(1);
        let tombstones = InMemoryTombstones::new();
        let core = Core {
            projects: InMemoryKnownProjects::new(tombstones.clone()),
            tombstones,
            transactions: InMemoryTransactions::new(),
            clock: FixedClock::new(heard_at),
        };

        // when: the deletion is heard
        core.forget_project(None, "project_loom", deleted_at)
            .await
            .expect("forgetting should succeed");

        // then: its tombstone outlives anything laid before it was heard
        assert_eq!(forgotten_before(&core, heard_at).await, 0);
        // and: it is forgotten once its time from hearing has passed
        assert_eq!(
            forgotten_before(&core, heard_at + Duration::SECOND).await,
            1
        );
    }

    #[tokio::test]
    async fn a_deletion_heard_before_the_clock_reaches_it_keeps_the_time_it_happened() {
        // given: a core whose clock lags behind the deletion
        let deleted_at = clock::at(1_000);
        let tombstones = InMemoryTombstones::new();
        let core = Core {
            projects: InMemoryKnownProjects::new(tombstones.clone()),
            tombstones,
            transactions: InMemoryTransactions::new(),
            clock: FixedClock::new(deleted_at - Duration::SECOND),
        };

        // when: the deletion is heard
        core.forget_project(None, "project_loom", deleted_at)
            .await
            .expect("forgetting should succeed");

        // then: its tombstone is dated when the deletion happened
        assert_eq!(forgotten_before(&core, deleted_at).await, 0);
        assert_eq!(
            forgotten_before(&core, deleted_at + Duration::SECOND).await,
            1
        );
    }
}
