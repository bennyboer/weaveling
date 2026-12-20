use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Version;
use time::OffsetDateTime;
use transacting::{Failure, LostRace, Transaction, Transactions};

use crate::{Block, BlockLink, KeptBlocks, KeptBlocksError};

/// The blocks a feature's core hears from the blocks feature.
///
/// A feature's listener of the blocks calls these methods.
/// This way every feature hears the blocks in the same way.
#[async_trait]
pub trait HearsBlocks: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// Keeps a block as made, as of its version, unless it was forgotten.
    async fn remember_blocked(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Keeps a block as lifted, as of its version, unless it was forgotten.
    async fn remember_lifted(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), Self::Refused>;

    /// Lets go of a block forgotten at a time, so that nothing heard of it later keeps it again.
    async fn forget_block(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), Self::Refused>;
}

/// A feature's core that keeps a copy of the blocks.
///
/// It hands over where it keeps the blocks and its transactions.
/// Then it hears every block through them in the same way, so no core writes the hearing again.
pub trait KeepsBlocks: Send + Sync {
    /// The core's own refusal, which a failure of the blocks or of a transaction becomes.
    type Refused: Error + From<KeptBlocksError> + From<Failure> + LostRace + Send + Sync + 'static;

    fn kept_blocks(&self) -> &dyn KeptBlocks;

    fn transactions(&self) -> &dyn Transactions;
}

#[async_trait]
impl<T: KeepsBlocks> HearsBlocks for T {
    type Refused = T::Refused;

    async fn remember_blocked(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        block: &Block,
        version: Version,
    ) -> Result<(), T::Refused> {
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_blocks()
                .remember_blocked(transaction, id, block, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    async fn remember_lifted(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        version: Version,
    ) -> Result<(), T::Refused> {
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_blocks()
                .remember_lifted(transaction, id, version)
                .await?;

            Ok::<_, T::Refused>(())
        })
    }

    async fn forget_block(
        &self,
        within: Option<&mut Transaction>,
        id: &BlockLink,
        at: OffsetDateTime,
    ) -> Result<(), T::Refused> {
        transacting::joining!(self.transactions(), within, |transaction| {
            self.kept_blocks().forget(transaction, id, at).await?;

            Ok::<_, T::Refused>(())
        })
    }
}
