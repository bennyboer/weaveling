use std::sync::Arc;

use access::{AccessAuthorizer, InMemoryAccess};
use authorizing::Authorizer;
use inbox::{Hearing, InMemoryInbox, Inbox};
use snapshots::Snapshots;
use transactions::Transactions;

use crate::{Context, Unprepared};

/// What a feature keeps of what the other features tell it: who may do what in its projects,
/// and which messages it has taken in already.
/// Built beside `EventSourced` on the same backend, it spares each feature the same lines.
pub struct Heard {
    pub access: AccessAuthorizer,
    pub inbox: Arc<dyn Inbox>,
}

impl Heard {
    /// What `feature` hears, kept in memory, its access changes told to its watches on every instance.
    /// With `snapshots`, the access joins them as `<feature>/access` and the inbox as `<feature>/inbox`.
    pub async fn in_memory(
        feature: &'static str,
        context: &Context,
        snapshots: Option<&Snapshots>,
    ) -> Result<Self, Unprepared> {
        let access = Arc::new(InMemoryAccess::new());
        let inbox = Arc::new(InMemoryInbox::new(context.clock.clone()));
        ::snapshots::join(snapshots, &format!("{feature}/access"), access.clone())?;
        ::snapshots::join(snapshots, &format!("{feature}/inbox"), inbox.clone())?;

        Ok(Self {
            access: AccessAuthorizer::new(access)
                .telling_through(context.access_changes_of(feature).await?),
            inbox,
        })
    }

    #[cfg(feature = "postgres")]
    pub async fn on_postgres(
        feature: &'static str,
        pool: &sqlx::PgPool,
        context: &Context,
    ) -> Result<Self, Unprepared> {
        Ok(Self {
            access: AccessAuthorizer::new(Arc::new(access::PostgresAccess::new(pool.clone())))
                .telling_through(context.access_changes_of(feature).await?),
            inbox: Arc::new(inbox::PostgresInbox::new(context.clock.clone())),
        })
    }

    /// The tables of what is heard, to be set up beside the feature's own.
    #[cfg(feature = "postgres")]
    pub fn postgres_migrations() -> Vec<sqlx::migrate::Migrator> {
        vec![
            inbox::postgres::migrations(),
            access::postgres::migrations(),
        ]
    }

    #[cfg(feature = "sqlite")]
    pub async fn on_sqlite(
        feature: &'static str,
        pool: &sqlx::SqlitePool,
        context: &Context,
    ) -> Result<Self, Unprepared> {
        Ok(Self {
            access: AccessAuthorizer::new(Arc::new(access::SqliteAccess::new(pool.clone())))
                .telling_through(context.access_changes_of(feature).await?),
            inbox: Arc::new(inbox::SqliteInbox::new(context.clock.clone())),
        })
    }

    /// The tables of what is heard, to be set up beside the feature's own.
    #[cfg(feature = "sqlite")]
    pub fn sqlite_migrations() -> Vec<sqlx::migrate::Migrator> {
        vec![inbox::sqlite::migrations(), access::sqlite::migrations()]
    }

    /// Who may do what, decided from the access heard.
    /// Without accounts there is nobody to tell apart, so the access allows everyone.
    pub fn authorizer(&self, context: &Context) -> Arc<dyn Authorizer> {
        if context.with_accounts {
            Arc::new(self.access.clone())
        } else {
            Arc::new(self.access.clone().without_accounts())
        }
    }

    /// Takes in messages through the inbox, in the feature's own transactions, each once.
    pub fn hearing(&self, transactions: Arc<dyn Transactions>) -> Hearing {
        Hearing::new(transactions, self.inbox.clone())
    }
}
