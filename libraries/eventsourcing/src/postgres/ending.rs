use time::OffsetDateTime;
use transactions::Transaction;

use crate::aggregate::{AggregateId, AggregateType};
use crate::postgres::PostgresEventStore;
use crate::store::StoreError;

const MARK: &str = "
    INSERT INTO ended_streams (aggregate, kind, ended_at)
    VALUES ($1, $2, $3)
    ON CONFLICT (aggregate, kind) DO NOTHING
";

const UNMARK: &str = "DELETE FROM ended_streams WHERE aggregate = $1 AND kind = $2";

const ENDED_AT: &str = "SELECT ended_at FROM ended_streams WHERE aggregate = $1 AND kind = $2";

const ENDED_BEFORE: &str = "
    SELECT aggregate
    FROM ended_streams
    WHERE kind = $1 AND ended_at < $2
    ORDER BY ended_at, aggregate
    LIMIT $3
";

impl<E> PostgresEventStore<E> {
    pub(super) async fn mark_ended(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
        at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query(MARK)
            .bind(aggregate.as_str())
            .bind(kind.as_str())
            .bind(clock::in_microseconds(at))
            .execute(
                transactions::postgres::connection(transaction)
                    .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?,
            )
            .await
            .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?;

        Ok(())
    }

    pub(super) async fn mark_going_on(
        &self,
        transaction: &mut Transaction,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<(), StoreError> {
        sqlx::query(UNMARK)
            .bind(aggregate.as_str())
            .bind(kind.as_str())
            .execute(
                transactions::postgres::connection(transaction)
                    .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?,
            )
            .await
            .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?;

        Ok(())
    }

    pub(super) async fn ended_at(
        &self,
        within: Option<&mut Transaction>,
        aggregate: &AggregateId,
        kind: AggregateType,
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        let found: Option<i64> = sqlx::query_scalar(ENDED_AT)
            .bind(aggregate.as_str())
            .bind(kind.as_str())
            .fetch_optional(
                transactions::postgres::reader(within, &self.pool)
                    .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?,
            )
            .await
            .map_err(|failure| StoreError::backend(aggregate, kind, failure.to_string()))?;

        found
            .map(|at| {
                clock::from_microseconds(at).ok_or_else(|| {
                    StoreError::backend(
                        aggregate,
                        kind,
                        format!("{at} was written where a time belongs"),
                    )
                })
            })
            .transpose()
    }

    pub(super) async fn ended_before(
        &self,
        kind: AggregateType,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        let nothing = AggregateId::from(String::new());
        let found: Vec<String> = sqlx::query_scalar(ENDED_BEFORE)
            .bind(kind.as_str())
            .bind(clock::in_microseconds(before))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(|failure| StoreError::backend(&nothing, kind, failure.to_string()))?;

        Ok(found.into_iter().map(AggregateId::from).collect())
    }
}
