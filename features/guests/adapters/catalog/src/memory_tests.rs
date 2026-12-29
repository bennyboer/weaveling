use async_trait::async_trait;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::{InMemoryTransactions, Transactions};

use crate::invitations_memory::InMemoryGuestInvitationCatalog;
use crate::suite::Workbench;

struct InMemory {
    transactions: InMemoryTransactions,
    invitations: InMemoryGuestInvitationCatalog,
    tombstones: InMemoryTombstones,
}

#[async_trait]
impl Workbench for InMemory {
    type Invitations = InMemoryGuestInvitationCatalog;

    async fn setup() -> Self {
        let tombstones = InMemoryTombstones::new();

        Self {
            transactions: InMemoryTransactions::new(),
            invitations: InMemoryGuestInvitationCatalog::new(tombstones.clone()),
            tombstones,
        }
    }

    fn invitations(&self) -> &Self::Invitations {
        &self.invitations
    }

    fn tombstones(&self) -> &dyn Tombstones {
        &self.tombstones
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {}
}

crate::conformance_tests!(InMemory);
