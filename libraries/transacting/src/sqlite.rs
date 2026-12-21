use std::any::Any;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};

use async_trait::async_trait;
use futures_util::future::BoxFuture;
use futures_util::stream::BoxStream;
use sqlx::sqlite::{SqliteQueryResult, SqliteRow, SqliteStatement, SqliteTypeInfo};
use sqlx::{Describe, Either, Execute, Executor, SqlStr, Sqlite, SqliteConnection, SqlitePool};
use tokio::sync::{Mutex as Queue, OwnedMutexGuard};

use crate::{Failure, Transaction, Transactions, Unit};

const BEGIN_WRITING: &str = "BEGIN IMMEDIATE";

static WRITERS: LazyLock<Mutex<HashMap<PathBuf, Arc<Queue<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone)]
pub struct SqliteTransactions {
    pool: SqlitePool,
    file: PathBuf,
    writing: Arc<Queue<()>>,
}

impl SqliteTransactions {
    pub fn new(pool: SqlitePool) -> Self {
        let file = pool.connect_options().get_filename().to_path_buf();
        let writing = WRITERS
            .lock()
            .expect("nothing panics holding the writers")
            .entry(file.clone())
            .or_default()
            .clone();

        Self {
            pool,
            file,
            writing,
        }
    }
}

#[async_trait]
impl Transactions for SqliteTransactions {
    async fn begin(&self) -> Result<Transaction, Failure> {
        let turn = self.writing.clone().lock_owned().await;
        let begun = self
            .pool
            .begin_with(BEGIN_WRITING)
            .await
            .map_err(|failure| Failure::Backend(Box::new(failure)))?;

        Ok(Transaction::of(SqliteUnit {
            begun,
            file: self.file.clone(),
            _turn: turn,
        }))
    }
}

struct SqliteUnit {
    begun: sqlx::Transaction<'static, Sqlite>,
    file: PathBuf,
    _turn: OwnedMutexGuard<()>,
}

#[async_trait]
impl Unit for SqliteUnit {
    async fn commit(self: Box<Self>) -> Result<(), Failure> {
        self.begun
            .commit()
            .await
            .map_err(|failure| Failure::Backend(Box::new(failure)))
    }

    fn as_any(&mut self) -> &mut dyn Any {
        self
    }
}

pub fn connection(transaction: &mut Transaction) -> Result<&mut SqliteConnection, Failure> {
    Ok(&mut *transaction.backend::<SqliteUnit>()?.begun)
}

/// The database file a transaction writes to.
pub fn file(transaction: &mut Transaction) -> Result<PathBuf, Failure> {
    Ok(transaction.backend::<SqliteUnit>()?.file.clone())
}

/// Where an adapter reads: on the connection of the transaction given, or on its pool where there is none.
/// A caller that holds a transaction passes it, so the read needs no second connection and sees what the transaction wrote.
pub fn reader<'c>(
    within: Option<&'c mut Transaction>,
    pool: &'c SqlitePool,
) -> Result<Reader<'c>, Failure> {
    Ok(match within {
        Some(transaction) => Reader::Within(connection(transaction)?),
        None => Reader::Pool(pool),
    })
}

/// A read on a transaction's connection or on the pool, as `reader` picks it.
#[derive(Debug)]
pub enum Reader<'c> {
    Within(&'c mut SqliteConnection),
    Pool(&'c SqlitePool),
}

impl<'c> Executor<'c> for Reader<'c> {
    type Database = Sqlite;

    fn fetch_many<'e, 'q: 'e, E>(
        self,
        query: E,
    ) -> BoxStream<'e, Result<Either<SqliteQueryResult, SqliteRow>, sqlx::Error>>
    where
        'c: 'e,
        E: 'q + Execute<'q, Sqlite>,
    {
        match self {
            Reader::Within(connection) => connection.fetch_many(query),
            Reader::Pool(pool) => pool.fetch_many(query),
        }
    }

    fn fetch_optional<'e, 'q: 'e, E>(
        self,
        query: E,
    ) -> BoxFuture<'e, Result<Option<SqliteRow>, sqlx::Error>>
    where
        'c: 'e,
        E: 'q + Execute<'q, Sqlite>,
    {
        match self {
            Reader::Within(connection) => connection.fetch_optional(query),
            Reader::Pool(pool) => pool.fetch_optional(query),
        }
    }

    fn prepare_with<'e>(
        self,
        sql: SqlStr,
        parameters: &'e [SqliteTypeInfo],
    ) -> BoxFuture<'e, Result<SqliteStatement, sqlx::Error>>
    where
        'c: 'e,
    {
        match self {
            Reader::Within(connection) => connection.prepare_with(sql, parameters),
            Reader::Pool(pool) => pool.prepare_with(sql, parameters),
        }
    }

    fn describe<'e>(self, sql: SqlStr) -> BoxFuture<'e, Result<Describe<Sqlite>, sqlx::Error>>
    where
        'c: 'e,
    {
        match self {
            Reader::Within(connection) => connection.describe(sql),
            Reader::Pool(pool) => pool.describe(sql),
        }
    }
}
