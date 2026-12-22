use async_trait::async_trait;
use test_harness::SqliteFixture;
use tombstones::{SqliteTombstones, Tombstones};
use transacting::{SqliteTransactions, Transactions};

use crate::invitations_sqlite::SqliteGuestInvitationCatalog;
use crate::sqlite;
use crate::subjects_sqlite::SqliteSubjectCatalog;
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    invitations: SqliteGuestInvitationCatalog,
    tombstones: SqliteTombstones,
    subjects: SqliteSubjectCatalog,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Invitations = SqliteGuestInvitationCatalog;
    type Subjects = SqliteSubjectCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("guests").await;
        tombstones::sqlite::migrations()
            .run(&pool)
            .await
            .expect("the tombstones should lay down beside");
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            invitations: SqliteGuestInvitationCatalog::new(pool.clone()),
            subjects: SqliteSubjectCatalog::new(pool.clone()),
            tombstones: SqliteTombstones::new(pool),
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

crate::conformance_tests!(OnSqlite);
