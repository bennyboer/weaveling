use async_trait::async_trait;
use transacting::{InMemoryTransactions, Transactions};

use crate::memory::{
    InMemoryAccountNameCatalog, InMemoryGuestInvitationCatalog, InMemorySubjectCatalog,
};
use crate::suite::Workbench;

struct InMemory {
    transactions: InMemoryTransactions,
    invitations: InMemoryGuestInvitationCatalog,
    subjects: InMemorySubjectCatalog,
    names: InMemoryAccountNameCatalog,
}

#[async_trait]
impl Workbench for InMemory {
    type Invitations = InMemoryGuestInvitationCatalog;
    type Subjects = InMemorySubjectCatalog;
    type Names = InMemoryAccountNameCatalog;

    async fn setup() -> Self {
        Self {
            transactions: InMemoryTransactions::new(),
            invitations: InMemoryGuestInvitationCatalog::new(),
            subjects: InMemorySubjectCatalog::new(),
            names: InMemoryAccountNameCatalog::new(),
        }
    }

    fn invitations(&self) -> &Self::Invitations {
        &self.invitations
    }

    fn subjects(&self) -> &Self::Subjects {
        &self.subjects
    }

    fn names(&self) -> &Self::Names {
        &self.names
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {}
}

crate::conformance_tests!(InMemory);
