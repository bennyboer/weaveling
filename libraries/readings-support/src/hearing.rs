use std::error::Error;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::Version;
use time::OffsetDateTime;
use transactions::{Failure, LostRace, Transaction, Transactions};

use crate::{KnownReadingCopies, ReadingCopiesError};

/// What a feature's core hears from the readings about their reading copies.
///
/// A feature's listener of the reading copies calls these methods.
/// This way every feature hears the reading copies in the same way.
#[async_trait]
pub trait HearsReadingCopies: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// Keeps until when a copy of a project is open as of a version of it, none if it is open with no end.
    async fn remember_reading_copy_opening(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Keeps the name a copy of a project goes by as of a version of it.
    async fn remember_reading_copy_name(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Forgets what is kept of a copy that was deleted at a time.
    async fn forget_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), Self::Refused>;
}

/// A feature's core that keeps what it heard of the reading copies.
///
/// It hands over where it keeps the copies, its transactions and its clock.
/// Then it hears every copy through them in the same way, so no core writes the hearing again.
pub trait KeepsReadingCopies: Send + Sync {
    /// The core's own refusal, which a failure of the copies or of a transaction becomes.
    type Refused: Error
        + From<ReadingCopiesError>
        + From<Failure>
        + LostRace
        + Send
        + Sync
        + 'static;

    fn kept_reading_copies(&self) -> &dyn KnownReadingCopies;

    fn transactions(&self) -> &dyn Transactions;

    /// The core's clock, which dates a tombstone when a deletion is heard later than it happened.
    fn clock(&self) -> &dyn Clock;
}

#[async_trait]
impl<T: KeepsReadingCopies> HearsReadingCopies for T {
    type Refused = T::Refused;

    /// Keeps until when a copy is open, unless a newer opening is kept or the copy is deleted.
    async fn remember_reading_copy_opening(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        project: &str,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_reading_copies()
                .remember_opening(transaction, copy, project, open_until, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Keeps the name a copy goes by, unless a newer one is kept or the copy is deleted.
    async fn remember_reading_copy_name(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        project: &str,
        name: &str,
        version: Version,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_reading_copies()
                .remember_name(transaction, copy, project, name, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    /// Forgets a deleted copy, and lays a tombstone at the time it was deleted, or when it is heard if that is later.
    /// So a deletion heard long after it happened keeps its tombstone as long as any other.
    async fn forget_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
        at: OffsetDateTime,
    ) -> Result<(), T::Refused> {
        transactions::joining!(self.transactions(), within, |transaction| {
            self.kept_reading_copies()
                .forget(transaction, copy, at.max(self.clock().now()))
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
    use tombstones::{InMemoryTombstones, Tombstones};
    use transactions::InMemoryTransactions;

    use super::*;
    use crate::{InMemoryKnownReadingCopies, ReadingCopyNames, ReadingCopyOpenings};

    #[derive(Debug, Error)]
    enum Refused {
        #[error("the reading copies failed")]
        ReadingCopies(#[from] ReadingCopiesError),
        #[error("the transaction failed")]
        Transaction(#[from] Failure),
    }

    impl LostRace for Refused {
        fn lost_race(&self) -> bool {
            matches!(self, Refused::Transaction(failure) if failure.lost_race())
        }
    }

    struct Core {
        copies: InMemoryKnownReadingCopies,
        tombstones: InMemoryTombstones,
        transactions: InMemoryTransactions,
        clock: FixedClock,
    }

    impl KeepsReadingCopies for Core {
        type Refused = Refused;

        fn kept_reading_copies(&self) -> &dyn KnownReadingCopies {
            &self.copies
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.transactions
        }

        fn clock(&self) -> &dyn Clock {
            &self.clock
        }
    }

    fn a_core_reading(now: OffsetDateTime) -> Core {
        let tombstones = InMemoryTombstones::new();

        Core {
            copies: InMemoryKnownReadingCopies::new(tombstones.clone()),
            tombstones,
            transactions: InMemoryTransactions::new(),
            clock: FixedClock::new(now),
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
    async fn what_is_heard_of_a_copy_is_kept_part_by_part() {
        // given: a core
        let core = a_core_reading(clock::at(1_000));

        // when: a copy's name and opening are heard
        core.remember_reading_copy_name(
            None,
            "copy_loom",
            "project_loom",
            "For Ada",
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");
        core.remember_reading_copy_opening(
            None,
            "copy_loom",
            "project_loom",
            Some(clock::at(5_000)),
            Version::of(1),
        )
        .await
        .expect("remembering should succeed");

        // then: both parts are kept
        assert_eq!(
            core.copies
                .name_of(None, "copy_loom")
                .await
                .expect("asking should succeed")
                .as_deref(),
            Some("For Ada")
        );
        assert_eq!(
            core.copies
                .opening_of(None, "copy_loom")
                .await
                .expect("asking should succeed")
                .and_then(|opening| opening.open_until),
            Some(clock::at(5_000))
        );
    }

    #[tokio::test]
    async fn a_deletion_heard_long_after_it_happened_lays_its_tombstone_when_it_is_heard() {
        // given: a core whose clock reads a day after the deletion happened
        let deleted_at = clock::at(1_000);
        let heard_at = deleted_at + Duration::days(1);
        let core = a_core_reading(heard_at);

        // when: the deletion is heard
        core.forget_reading_copy(None, "copy_loom", deleted_at)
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
        let core = a_core_reading(deleted_at - Duration::SECOND);

        // when: the deletion is heard
        core.forget_reading_copy(None, "copy_loom", deleted_at)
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
