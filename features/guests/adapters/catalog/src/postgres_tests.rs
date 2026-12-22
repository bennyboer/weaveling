use async_trait::async_trait;
use test_harness::PostgresFixture;
use tombstones::{PostgresTombstones, Tombstones};
use transacting::{PostgresTransactions, Transactions};

use crate::invitations_postgres::PostgresGuestInvitationCatalog;
use crate::postgres;
use crate::subjects_postgres::PostgresSubjectCatalog;
use crate::suite::Workbench;

struct OnPostgres {
    fixture: PostgresFixture,
    transactions: PostgresTransactions,
    invitations: PostgresGuestInvitationCatalog,
    tombstones: PostgresTombstones,
    subjects: PostgresSubjectCatalog,
}

#[async_trait]
impl Workbench for OnPostgres {
    type Invitations = PostgresGuestInvitationCatalog;
    type Subjects = PostgresSubjectCatalog;

    async fn setup() -> Self {
        let fixture = PostgresFixture::setup().await;
        let pool = fixture.create_schema("guests").await;
        tombstones::postgres::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside");
        postgres::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty namespace");

        Self {
            fixture,
            transactions: PostgresTransactions::new(pool.clone()),
            invitations: PostgresGuestInvitationCatalog::new(pool.clone()),
            subjects: PostgresSubjectCatalog::new(pool.clone()),
            tombstones: PostgresTombstones::new(pool),
        }
    }

    fn invitations(&self) -> &Self::Invitations {
        &self.invitations
    }

    fn subjects(&self) -> &Self::Subjects {
        &self.subjects
    }

    fn tombstones(&self) -> &dyn Tombstones {
        &self.tombstones
    }

    fn transactions(&self) -> &dyn Transactions {
        &self.transactions
    }

    async fn cleanup(self) {
        self.fixture.cleanup().await;
    }
}

crate::conformance_tests!(OnPostgres);
