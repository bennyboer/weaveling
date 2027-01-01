use async_trait::async_trait;
use eventsourcing::Version;
use sqlx::migrate::Migrator;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

use crate::{KnownOutlines, OutlinedSection, OutlinesError};

const REMEMBER: &str = "
    INSERT INTO known_outlines (project, sections, version)
    SELECT $1, $2, $3
    WHERE NOT EXISTS (SELECT 1 FROM tombstones WHERE kind = 'outline' AND id = $1)
    ON CONFLICT (project) DO UPDATE
    SET sections = excluded.sections, version = excluded.version
    WHERE known_outlines.version < excluded.version
";

const LAY_TOMBSTONE: &str = "
    INSERT INTO tombstones (kind, id, laid_at) VALUES ('outline', $1, $2)
    ON CONFLICT DO NOTHING
";

const FORGET: &str = "DELETE FROM known_outlines WHERE project = $1";

const SECTIONS_OF: &str = "SELECT sections FROM known_outlines WHERE project = $1";

const LEDGER: &str = "_sqlx_migrations_known_outlines";

/// The table of what is kept of the outlines, with a ledger of its own beside the feature's.
/// The tombstones' own migrations lay their table beside it.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

/// What a feature keeps of the works' outlines, stored on PostgreSQL in the feature's own database.
/// Updates are written in the listener's transaction. Questions are read in the caller's transaction, or on the feature's own pool.
pub struct PostgresKnownOutlines {
    pool: PgPool,
}

impl PostgresKnownOutlines {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn counted(version: Version) -> Result<i64, OutlinesError> {
    i64::try_from(version.count()).map_err(OutlinesError::backend)
}

#[async_trait]
impl KnownOutlines for PostgresKnownOutlines {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &str,
        sections: &[OutlinedSection],
        version: Version,
    ) -> Result<bool, OutlinesError> {
        let kept = sqlx::query(REMEMBER)
            .bind(project)
            .bind(crate::kept::to_column(sections))
            .bind(counted(version)?)
            .execute(postgres::connection(transaction).map_err(OutlinesError::backend)?)
            .await
            .map_err(OutlinesError::backend)?;

        Ok(kept.rows_affected() > 0)
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), OutlinesError> {
        let connection = postgres::connection(transaction).map_err(OutlinesError::backend)?;
        sqlx::query(LAY_TOMBSTONE)
            .bind(project)
            .bind(clock::in_microseconds(at))
            .execute(&mut *connection)
            .await
            .map_err(OutlinesError::backend)?;
        sqlx::query(FORGET)
            .bind(project)
            .execute(&mut *connection)
            .await
            .map_err(OutlinesError::backend)?;

        Ok(())
    }

    async fn sections_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<Option<Vec<OutlinedSection>>, OutlinesError> {
        let Some(row) = sqlx::query(SECTIONS_OF)
            .bind(project)
            .fetch_optional(postgres::reader(within, &self.pool).map_err(OutlinesError::backend)?)
            .await
            .map_err(OutlinesError::backend)?
        else {
            return Ok(None);
        };
        let sections: String = row.try_get("sections").map_err(OutlinesError::backend)?;

        crate::kept::read(&sections).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use test_harness::PostgresFixture;
    use tombstones::{PostgresTombstones, Tombstones};
    use transactions::{PostgresTransactions, Transactions, Tried};

    use super::*;
    use crate::suite::Workbench;

    struct OnPostgres {
        fixture: PostgresFixture,
        store: PostgresKnownOutlines,
        tombstones: PostgresTombstones,
        transactions: PostgresTransactions,
    }

    #[async_trait]
    impl Workbench for OnPostgres {
        type Store = PostgresKnownOutlines;

        async fn setup() -> Self {
            let fixture = PostgresFixture::setup().await;
            let pool: PgPool = fixture.create_schema("known_outlines").await;
            migrations()
                .run(&pool)
                .await
                .expect("the schema should lay down in an empty namespace");
            tombstones::postgres::migrations()
                .run(&pool)
                .await
                .expect("the tombstones should lay down beside it");

            Self {
                fixture,
                store: PostgresKnownOutlines::new(pool.clone()),
                tombstones: PostgresTombstones::new(pool.clone()),
                transactions: PostgresTransactions::new(pool),
            }
        }

        fn store(&self) -> &Self::Store {
            &self.store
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

    #[tokio::test]
    async fn an_outline_forgotten_while_it_is_being_kept_is_not_kept() {
        // given: a work's outline being kept
        let bench = OnPostgres::setup().await;
        let mut keeping = bench
            .transactions
            .begin()
            .await
            .expect("beginning should succeed");
        let sections = vec![OutlinedSection {
            section: "section_market".to_owned(),
            depth: 0,
            title: None,
            scenes: vec![],
        }];
        bench
            .store
            .remember(&mut keeping, "project_loom", &sections, Version::of(1))
            .await
            .expect("remembering should succeed");

        // when: the outline is forgotten meanwhile
        tokio::join!(
            async {
                transactions::retrying!(&bench.transactions, |forgetting| {
                    bench
                        .store
                        .forget(forgetting, "project_loom", OffsetDateTime::UNIX_EPOCH)
                        .await
                        .map_err(Tried::Refused)
                })
                .expect("forgetting should succeed");
            },
            async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                match keeping.finish().await {
                    Ok(()) | Err(transactions::Failure::LostRace) => {}
                    Err(failed) => panic!("committing should succeed or lose the race: {failed:?}"),
                }
            }
        );

        // then: no sections are kept
        assert_eq!(
            bench
                .store
                .sections_of(None, "project_loom")
                .await
                .expect("asking should succeed"),
            None,
            "a forgetting that did not wait for the outline under way would leave it, for a work that is gone"
        );
        bench.cleanup().await;
    }
}
