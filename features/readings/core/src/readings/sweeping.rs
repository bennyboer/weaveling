use eventsourcing::{AccountId, Agent, AggregateId, ServiceError};
use transactions::Transaction;

use crate::error::ReadingsError;
use crate::id::ReadingCopyId;
use crate::link::ProjectLink;
use crate::reading_copy::{ReadingCopyCommand, ReadingCopyError};
use crate::readings::ReadingsCore;

impl ReadingsCore {
    /// Deletes, as the system, at most so many copies whose deletion has come, with what they hold.
    /// Returns how many it deleted; a copy deleted already, and not yet gone from the list, is not counted.
    pub async fn delete_due_copies(&self, at_most: u64) -> Result<u64, ReadingsError> {
        let mut deleted = 0;
        for copy in self
            .copies
            .due_for_deletion(self.clock.now(), at_most)
            .await?
        {
            if self.delete_by_the_system(&copy).await? {
                deleted += 1;
            }
        }

        Ok(deleted)
    }

    /// Deletes, as the system, every copy of a deleted project, with what each holds.
    /// The copies are found by what they hold, kept with each copy as it was made, so even one the list has not heard of yet is found.
    pub async fn sweep_project(&self, project: &str) -> Result<(), ReadingsError> {
        for copy in self
            .reading_copy_contents
            .copies_of(&ProjectLink::from(project))
            .await?
        {
            self.delete_by_the_system(&copy).await?;
        }

        Ok(())
    }

    /// Forgets, as the system, that a deleted account made copies; the copies stay with their projects.
    /// Each copy's past events are compacted into one snapshot, so they no longer name the account,
    /// and the messages they went out as are forgotten too.
    pub async fn forget_maker(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<(), ReadingsError> {
        let made = self.copies.made_by(account).await?;

        transactions::joining!(&*self.transactions, within, |transaction| {
            for copy in &made {
                let aggregate = AggregateId::from(copy);
                let Some(forgotten) = self
                    .events
                    .execute_if_any(
                        transaction,
                        &aggregate,
                        ReadingCopyCommand::ForgetMaker(account.clone()),
                        &Agent::System,
                    )
                    .await?
                else {
                    continue;
                };
                if forgotten.events.is_empty() {
                    continue;
                }
                self.events
                    .compact(transaction, &aggregate, &Agent::System)
                    .await?;
                self.events
                    .forget_published(transaction, &aggregate)
                    .await?;
                self.catalogue(Some(&mut *transaction), copy).await?;
            }

            Ok(())
        })
    }

    /// Deletes a copy as the system, with what it holds; whether it was there to delete.
    async fn delete_by_the_system(&self, copy: &ReadingCopyId) -> Result<bool, ReadingsError> {
        let deleted = transactions::retrying!(&*self.transactions, |transaction| {
            let Some(_) = self
                .events
                .execute_if_any(
                    transaction,
                    &AggregateId::from(copy),
                    ReadingCopyCommand::Delete,
                    &Agent::System,
                )
                .await?
            else {
                return Ok(false);
            };
            self.reading_copy_contents.forget(transaction, copy).await?;

            Ok::<_, ReadingsError>(true)
        });

        match deleted {
            Err(ReadingsError::Events(ServiceError::Refused(ReadingCopyError::Deleted))) => {
                Ok(false)
            }
            carried_out => carried_out,
        }
    }
}
