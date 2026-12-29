use async_trait::async_trait;
use invitations_core::{CatalogError, TokenKey, TokenKeys};
use sqlx::PgPool;

const DRAW_KEY: &str =
    "INSERT INTO token_key (only_one, key) VALUES (TRUE, $1) ON CONFLICT (only_one) DO NOTHING";

const KEPT_KEY: &str = "SELECT key FROM token_key";

pub struct PostgresTokenKeys {
    pool: PgPool,
}

impl PostgresTokenKeys {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl TokenKeys for PostgresTokenKeys {
    async fn key(&self) -> Result<TokenKey, CatalogError> {
        let kept: Option<Vec<u8>> = sqlx::query_scalar(KEPT_KEY)
            .fetch_optional(&self.pool)
            .await
            .map_err(CatalogError::backend)?;
        let kept = match kept {
            Some(kept) => kept,
            None => {
                let drawn = TokenKey::drawn();
                transactions::postgres::retried(|| {
                    sqlx::query(DRAW_KEY)
                        .bind(drawn.as_bytes())
                        .execute(&self.pool)
                })
                .await
                .map_err(CatalogError::backend)?;
                sqlx::query_scalar(KEPT_KEY)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(CatalogError::backend)?
            }
        };

        TokenKey::kept(&kept)
            .ok_or_else(|| CatalogError::Backend("the token key kept is not 32 bytes".into()))
    }
}
