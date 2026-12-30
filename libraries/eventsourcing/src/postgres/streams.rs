use crate::aggregate::{AggregateId, AggregateType};
use crate::postgres::PostgresEventStore;
use crate::store::StoreError;

const AFTER: &str = "
    WITH RECURSIVE found(aggregate) AS (
        SELECT (
            SELECT first.aggregate
            FROM events AS first
            WHERE first.kind = $1 AND first.aggregate > $2
            ORDER BY first.aggregate
            LIMIT 1
        )
        UNION ALL
        SELECT (
            SELECT later.aggregate
            FROM events AS later
            WHERE later.kind = $1 AND later.aggregate > found.aggregate
            ORDER BY later.aggregate
            LIMIT 1
        )
        FROM found
        WHERE found.aggregate IS NOT NULL
    )
    SELECT aggregate
    FROM found
    WHERE aggregate IS NOT NULL
    LIMIT $3
";

impl<E> PostgresEventStore<E> {
    pub(super) async fn streams(
        &self,
        kind: AggregateType,
        after: Option<&AggregateId>,
        at_most: u64,
    ) -> Result<Vec<AggregateId>, StoreError> {
        let nothing = AggregateId::from(String::new());
        let found: Vec<String> = sqlx::query_scalar(AFTER)
            .bind(kind.as_str())
            .bind(after.map_or("", AggregateId::as_str))
            .bind(i64::try_from(at_most).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await
            .map_err(|failure| StoreError::backend(&nothing, kind, failure.to_string()))?;

        Ok(found.into_iter().map(AggregateId::from).collect())
    }
}
