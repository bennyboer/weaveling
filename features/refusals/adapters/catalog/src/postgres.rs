use async_trait::async_trait;
use messaging::{ListenerName, Message};
use refusals_core::{
    CatalogError, GivenUp, Refusal, RefusalCatalog, RefusalFilter, RefusalId, RefusalsFound,
    RefusalsSummary,
};
use sqlx::migrate::Migrator;
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{PgPool, Row};
use time::OffsetDateTime;
use transactions::Transaction;
use transactions::postgres;

const KEEP: &str = "
    INSERT INTO refusals
        (refusal, listener, message, occurred_at, attempts, why, given_up_at)
    VALUES ($1, $2, $3, $4, $5, $6, $7)
    ON CONFLICT (refusal) DO NOTHING
";

const FOUND: &str = "
    SELECT refusal, listener, message, attempts, why, given_up_at, acknowledged_at
    FROM refusals
    WHERE ($1::TEXT IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
    ORDER BY refusal DESC
    LIMIT $3
";

const COUNTED: &str = "
    SELECT count(*) AS matching,
           count(*) FILTER (WHERE settled) AS settled,
           count(*) FILTER (WHERE NOT settled AND occurred_at < $3) AS too_old
    FROM (
        SELECT refusals.occurred_at,
               coalesce(refusals.occurred_at < rebuilt.rebuilt_from, FALSE) AS settled
        FROM refusals
        LEFT JOIN refusals_rebuilt AS rebuilt ON rebuilt.listener = refusals.listener
        WHERE ($1::TEXT IS NULL OR refusals.listener = $1)
          AND ($2 OR refusals.acknowledged_at IS NULL)
    ) AS matched
";

const REBUILT_FROM: &str = "
    SELECT listener, rebuilt_from FROM refusals_rebuilt ORDER BY listener
";

const REMEMBER_REBUILT: &str = "
    INSERT INTO refusals_rebuilt (listener, rebuilt_from)
    VALUES ($1, $2)
    ON CONFLICT (listener)
    DO UPDATE SET rebuilt_from = greatest(refusals_rebuilt.rebuilt_from, excluded.rebuilt_from)
";

const LET_GO: &str = "
    DELETE FROM refusals
    WHERE refusal = $1
      AND EXISTS (
          SELECT 1 FROM refusals_rebuilt AS rebuilt
          WHERE rebuilt.listener = refusals.listener
            AND refusals.occurred_at < rebuilt.rebuilt_from
      )
";

const LET_GO_SETTLED: &str = "
    DELETE FROM refusals
    WHERE ($1::TEXT IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
      AND EXISTS (
          SELECT 1 FROM refusals_rebuilt AS rebuilt
          WHERE rebuilt.listener = refusals.listener
            AND refusals.occurred_at < rebuilt.rebuilt_from
      )
";

const REFUSING_LISTENERS: &str = "
    SELECT listener, count(*) AS refused
    FROM refusals
    WHERE $1 OR acknowledged_at IS NULL
    GROUP BY listener
    ORDER BY refused DESC, listener
";

const SUMMARY: &str = "
    SELECT EXISTS (SELECT 1 FROM refusals) AS any,
           (SELECT max(refusal) FROM refusals WHERE acknowledged_at IS NULL)
               AS newest_not_acknowledged
";

const TAKE_BACK_ALL: &str = "
    DELETE FROM refusals
    WHERE ($1::TEXT IS NULL OR listener = $1) AND ($2 OR acknowledged_at IS NULL)
      AND occurred_at >= $3
    RETURNING refusal, listener, message, attempts, why, given_up_at, acknowledged_at
";

const TAKE_BACK: &str = "
    DELETE FROM refusals
    WHERE refusal = $1
    RETURNING refusal, listener, message, attempts, why, given_up_at, acknowledged_at
";

const ACKNOWLEDGE: &str = "
    UPDATE refusals
    SET acknowledged_at = coalesce(acknowledged_at, $2)
    WHERE refusal = $1
";

const FORGET_OLD_ACKNOWLEDGED: &str = "
    DELETE FROM refusals
    WHERE refusal IN (
        SELECT refusal FROM refusals
        WHERE occurred_at < $1 AND acknowledged_at IS NOT NULL
        ORDER BY refusal
        LIMIT $2
    )
";

const FORGET_OLD_UNACKNOWLEDGED: &str = "
    DELETE FROM refusals
    WHERE refusal IN (
        SELECT refusal FROM refusals
        WHERE occurred_at < $1 AND acknowledged_at IS NULL
        ORDER BY refusal
        LIMIT $2
    )
";

const FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD: &str = "
    UPDATE refusals
    SET message = jsonb_set(message, '{payload}', 'null'::JSONB)
    WHERE refusal IN (
        SELECT refusal FROM refusals
        WHERE occurred_at < $1 AND acknowledged_at IS NULL
          AND message -> 'payload' <> 'null'::JSONB
        ORDER BY refusal
        LIMIT $2
    )
";

pub fn migrations() -> Migrator {
    sqlx::migrate!("./migrations/postgres")
}

pub struct PostgresRefusalCatalog {
    pool: PgPool,
}

impl PostgresRefusalCatalog {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn refusal_in(row: &PgRow) -> Result<Refusal, CatalogError> {
    let id: String = row.try_get("refusal").map_err(CatalogError::backend)?;
    let listener: String = row.try_get("listener").map_err(CatalogError::backend)?;
    let Json(message): Json<Message> = row.try_get("message").map_err(CatalogError::backend)?;

    Ok(Refusal {
        id: id.parse().map_err(CatalogError::backend)?,
        listener: ListenerName::parse(&listener).map_err(CatalogError::backend)?,
        message,
        attempts: row.try_get("attempts").map_err(CatalogError::backend)?,
        why: row.try_get("why").map_err(CatalogError::backend)?,
        given_up_at: crate::postgres::moment(
            row.try_get("given_up_at").map_err(CatalogError::backend)?,
        )?,
        acknowledged_at: row
            .try_get::<Option<i64>, _>("acknowledged_at")
            .map_err(CatalogError::backend)?
            .map(crate::postgres::moment)
            .transpose()?,
    })
}

fn moment(stored: i64) -> Result<OffsetDateTime, CatalogError> {
    clock::from_microseconds(stored).ok_or_else(|| {
        CatalogError::backend(std::io::Error::other(format!("not a moment: {stored}")))
    })
}

fn rebuilt_from_in(row: &PgRow) -> Result<(ListenerName, OffsetDateTime), CatalogError> {
    let listener: String = row.try_get("listener").map_err(CatalogError::backend)?;

    Ok((
        ListenerName::parse(&listener).map_err(CatalogError::backend)?,
        crate::postgres::moment(row.try_get("rebuilt_from").map_err(CatalogError::backend)?)?,
    ))
}

fn listener_in(row: &PgRow) -> Result<(ListenerName, i64), CatalogError> {
    let listener: String = row.try_get("listener").map_err(CatalogError::backend)?;

    Ok((
        ListenerName::parse(&listener).map_err(CatalogError::backend)?,
        row.try_get("refused").map_err(CatalogError::backend)?,
    ))
}

#[async_trait]
impl RefusalCatalog for PostgresRefusalCatalog {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        given_up: &GivenUp,
    ) -> Result<(), CatalogError> {
        sqlx::query(KEEP)
            .bind(refusal.to_string())
            .bind(given_up.listener.as_str())
            .bind(Json(&given_up.message))
            .bind(clock::in_microseconds(given_up.message.occurred_at))
            .bind(given_up.attempts)
            .bind(&given_up.why)
            .bind(clock::in_microseconds(given_up.at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn found(
        &self,
        filter: &RefusalFilter,
        now: OffsetDateTime,
        at_most: i64,
    ) -> Result<RefusalsFound, CatalogError> {
        let mut connection = self.pool.acquire().await.map_err(CatalogError::backend)?;
        let listener = filter.listener.as_ref().map(ListenerName::as_str);

        let refusals = sqlx::query(FOUND)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(at_most)
            .fetch_all(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        let counted = sqlx::query(COUNTED)
            .bind(listener)
            .bind(filter.acknowledged_too)
            .bind(clock::in_microseconds(refusals_core::retriable_since(now)))
            .fetch_one(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        let listeners = sqlx::query(REFUSING_LISTENERS)
            .bind(filter.acknowledged_too)
            .fetch_all(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;

        let rebuilt_from = sqlx::query(REBUILT_FROM)
            .fetch_all(&mut *connection)
            .await
            .map_err(CatalogError::backend)?;
        let shown: Vec<Refusal> = refusals
            .iter()
            .map(crate::postgres::refusal_in)
            .collect::<Result<_, _>>()?;

        Ok(RefusalsFound {
            matching: counted.try_get("matching").map_err(CatalogError::backend)?,
            too_old: counted.try_get("too_old").map_err(CatalogError::backend)?,
            listeners: listeners
                .iter()
                .map(crate::postgres::listener_in)
                .collect::<Result<_, _>>()?,
            settled: counted.try_get("settled").map_err(CatalogError::backend)?,
            rebuilt_from: rebuilt_from
                .iter()
                .map(crate::postgres::rebuilt_from_in)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .filter(|(listener, _)| shown.iter().any(|refusal| &refusal.listener == listener))
                .collect(),
            refusals: shown,
        })
    }

    async fn summary(&self) -> Result<RefusalsSummary, CatalogError> {
        let summed = sqlx::query(SUMMARY)
            .fetch_one(&self.pool)
            .await
            .map_err(CatalogError::backend)?;
        let newest: Option<String> = summed
            .try_get("newest_not_acknowledged")
            .map_err(CatalogError::backend)?;

        Ok(RefusalsSummary {
            any: summed.try_get("any").map_err(CatalogError::backend)?,
            newest_not_acknowledged: newest
                .map(|written| written.parse().map_err(CatalogError::backend))
                .transpose()?,
        })
    }

    async fn take_back_all(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
        now: OffsetDateTime,
    ) -> Result<Vec<Refusal>, CatalogError> {
        let taken = sqlx::query(TAKE_BACK_ALL)
            .bind(filter.listener.as_ref().map(ListenerName::as_str))
            .bind(filter.acknowledged_too)
            .bind(clock::in_microseconds(refusals_core::retriable_since(now)))
            .fetch_all(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        let mut taken = taken
            .iter()
            .map(crate::postgres::refusal_in)
            .collect::<Result<Vec<_>, _>>()?;
        taken.sort_by_key(|refusal| refusal.id);

        Ok(taken)
    }

    async fn take_back(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<Option<Refusal>, CatalogError> {
        sqlx::query(TAKE_BACK)
            .bind(refusal.to_string())
            .fetch_optional(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .as_ref()
            .map(crate::postgres::refusal_in)
            .transpose()
    }

    async fn remember_rebuilt(
        &self,
        transaction: &mut Transaction,
        listener: &ListenerName,
        from: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(REMEMBER_REBUILT)
            .bind(listener.as_str())
            .bind(clock::in_microseconds(from))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn let_go(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
    ) -> Result<bool, CatalogError> {
        let let_go = sqlx::query(LET_GO)
            .bind(refusal.to_string())
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected();

        Ok(let_go > 0)
    }

    async fn let_go_settled(
        &self,
        transaction: &mut Transaction,
        filter: &RefusalFilter,
    ) -> Result<u64, CatalogError> {
        Ok(sqlx::query(LET_GO_SETTLED)
            .bind(filter.listener.as_ref().map(ListenerName::as_str))
            .bind(filter.acknowledged_too)
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }

    async fn acknowledge(
        &self,
        transaction: &mut Transaction,
        refusal: RefusalId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        sqlx::query(ACKNOWLEDGE)
            .bind(refusal.to_string())
            .bind(clock::in_microseconds(at))
            .execute(postgres::connection(transaction).map_err(CatalogError::backend)?)
            .await
            .map_err(CatalogError::backend)?;

        Ok(())
    }

    async fn forget_old(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        let at_most = i64::try_from(at_most).unwrap_or(i64::MAX);
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;

        let deleted = sqlx::query(FORGET_OLD_ACKNOWLEDGED)
            .bind(clock::in_microseconds(before))
            .bind(at_most)
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected();
        let blanked = sqlx::query(FORGET_WHAT_OLD_UNACKNOWLEDGED_TOLD)
            .bind(clock::in_microseconds(before))
            .bind(at_most)
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected();

        Ok(deleted + blanked)
    }

    async fn forget_unacknowledged(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        let at_most = i64::try_from(at_most).unwrap_or(i64::MAX);
        let connection = postgres::connection(transaction).map_err(CatalogError::backend)?;

        Ok(sqlx::query(FORGET_OLD_UNACKNOWLEDGED)
            .bind(clock::in_microseconds(before))
            .bind(at_most)
            .execute(&mut *connection)
            .await
            .map_err(CatalogError::backend)?
            .rows_affected())
    }
}
