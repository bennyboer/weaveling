use access::HearsOperators;
use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use transacting::Transaction;

use crate::error::RefusalsError;
use crate::refusals::RefusalsCore;

#[async_trait]
impl HearsOperators for RefusalsCore {
    type Refused = RefusalsError;

    /// Stores whether an account runs the instance, as the accounts feature reported it at a version.
    async fn remember_operator(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        operator: bool,
    ) -> Result<(), RefusalsError> {
        let now = self.clock.now();

        transacting::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_operator(transaction, account, version, operator, now)
                .await?;

            Ok::<_, RefusalsError>(())
        })
    }
}
