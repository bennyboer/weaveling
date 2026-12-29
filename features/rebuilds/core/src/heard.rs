use access::HearsOperators;
use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transactions::Transaction;

use crate::error::RebuildsError;
use crate::rebuilds::RebuildsCore;

#[async_trait]
impl HearsOperators for RebuildsCore {
    type Refused = RebuildsError;

    /// Stores whether an account runs the instance, as the accounts feature reported it at a version.
    async fn remember_operator(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        operator: bool,
    ) -> Result<(), RebuildsError> {
        let now = self.clock.now();

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_operator(transaction, account, version, operator, now)
                .await?;

            Ok::<_, RebuildsError>(())
        })
    }
}

impl RebuildsCore {
    /// Forgets the tombstones the kept access laid before `before`, at most `at_most` of each kind,
    /// once no late word about what ended can arrive any more. Answers how many it forgot.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, RebuildsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            Ok::<_, RebuildsError>(
                self.access
                    .forget_tombstones_laid_before(transaction, before, at_most)
                    .await?,
            )
        })
    }
}
