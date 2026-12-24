#![cfg(feature = "postgres")]

mod journeys;
mod mail_drop;
mod postgres;

use postgres::OnPostgres;

journeys!(OnPostgres);
