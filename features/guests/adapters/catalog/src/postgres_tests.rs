use async_trait::async_trait;
use test_harness::PostgresFixture;
use transacting::{PostgresTransactions, Transactions};

use crate::postgres;
use crate::postgres::{
    PostgresAccountNameCatalog, PostgresGuestInvitationCatalog, PostgresSubjectCatalog,
};
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    invitations: PostgresGuestInvitationCatalog,
    subjects: PostgresSubjectCatalog,
    names: PostgresAccountNameCatalog,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Invitations = PostgresGuestInvitationCatalog;
    type Subjects = PostgresSubjectCatalog;
    type Names = PostgresAccountNameCatalog;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("guests").await;
        postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty namespace");

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            invitations: PostgresGuestInvitationCatalog::new(pool.clone()),
            names: PostgresAccountNameCatalog::new(pool.clone()),
            subjects: PostgresSubjectCatalog::new(pool),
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

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnPostgres);
