use sqlx::migrate::Migrator;

const LEDGER: &str = "_sqlx_migrations_asset_summaries";

/// The tables of every catalog in the crate.
pub fn migrations() -> Migrator {
    let mut laying = sqlx::migrate!("./migrations/postgres");
    laying.dangerous_set_table_name(LEDGER);

    laying
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ledger_is_the_catalogs_own() {
        // expect: the ledger is neither the default one nor the contents'
        assert_eq!(migrations().table_name, LEDGER);
        assert_ne!(migrations().table_name, Migrator::DEFAULT.table_name);
        assert_ne!(
            migrations().table_name,
            "_sqlx_migrations_asset_contents",
            "the contents lay their table down in the same schema"
        );
    }
}
