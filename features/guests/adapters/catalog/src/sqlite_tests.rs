use async_trait::async_trait;
use test_harness::SqliteFixture;
use transacting::{SqliteTransactions, Transactions};

use crate::sqlite;
use crate::sqlite::{SqliteAccountNameCatalog, SqliteGuestInvitationCatalog, SqliteSubjectCatalog};
use crate::suite::Workbench;

struct OnSqlite {
    fixture: SqliteFixture,
    transactions: SqliteTransactions,
    invitations: SqliteGuestInvitationCatalog,
    subjects: SqliteSubjectCatalog,
    names: SqliteAccountNameCatalog,
}

#[async_trait]
impl Workbench for OnSqlite {
    type Invitations = SqliteGuestInvitationCatalog;
    type Subjects = SqliteSubjectCatalog;
    type Names = SqliteAccountNameCatalog;

    async fn setup() -> Self {
        let fixture = SqliteFixture::setup();
        let pool = fixture.create_database("guests").await;
        sqlite::migrations()
            .run(&pool)
            .await
            .expect("the schema should lay down in an empty file");

        Self {
            fixture,
            transactions: SqliteTransactions::new(pool.clone()),
            invitations: SqliteGuestInvitationCatalog::new(pool.clone()),
            names: SqliteAccountNameCatalog::new(pool.clone()),
            subjects: SqliteSubjectCatalog::new(pool),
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

crate::conformance_tests!(OnSqlite);
