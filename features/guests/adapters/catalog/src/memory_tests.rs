use async_trait::async_trait;
use transacting::{InMemoryTransactions, Transactions};

use crate::invitations_memory::InMemoryGuestInvitationCatalog;
use crate::subjects_memory::InMemorySubjectCatalog;
use crate::suite::Workbench;

struct InMemory {
    transactions: InMemoryTransactions,
    invitations: InMemoryGuestInvitationCatalog,
    subjects: InMemorySubjectCatalog,
}

#[async_trait]
impl Workbench for InMemory {
    type Invitations = InMemoryGuestInvitationCatalog;
    type Subjects = InMemorySubjectCatalog;

    async fn setup() -> Self {
        Self {
            transactions: InMemoryTransactions::new(),
            invitations: InMemoryGuestInvitationCatalog::new(),
            subjects: InMemorySubjectCatalog::new(),
        }
    }

    fn invitations(&self) -> &Self::Invitations {
        &self.invitations
    }

    fn subjects(&self) -> &Self::Subjects {
        &self.subjects
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {}
}

crate::conformance_tests!(InMemory);
