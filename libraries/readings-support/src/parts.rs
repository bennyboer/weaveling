use std::collections::HashMap;

use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::ReadingCopiesError;

/// The project a reading copy is of, and until when it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening {
    pub project: String,
    /// None if the copy is open with no end.
    pub open_until: Option<OffsetDateTime>,
}

/// Until when reading copies are open.
#[async_trait]
pub trait ReadingCopyOpenings: Send + Sync {
    /// The openings of those copies asked for whose opening was heard.
    /// A copy whose name alone was heard has no opening yet.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn openings_of(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, Opening>, ReadingCopiesError>;

    /// The opening of a copy, if it was heard.
    async fn opening_of(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
    ) -> Result<Option<Opening>, ReadingCopiesError> {
        Ok(self.openings_of(within, &[copy]).await?.remove(copy))
    }

    /// The copies whose opening was heard and that closed before a time, the earliest closed first.
    async fn closed_before(
        &self,
        within: Option<&mut Transaction>,
        before: OffsetDateTime,
    ) -> Result<Vec<String>, ReadingCopiesError>;
}

/// The names reading copies go by.
#[async_trait]
pub trait ReadingCopyNames: Send + Sync {
    /// The names of those copies asked for whose name is kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        copies: &[&str],
    ) -> Result<HashMap<String, String>, ReadingCopiesError>;

    /// The name of a copy, if it is kept.
    async fn name_of(
        &self,
        within: Option<&mut Transaction>,
        copy: &str,
    ) -> Result<Option<String>, ReadingCopiesError> {
        Ok(self.names_of(within, &[copy]).await?.remove(copy))
    }
}
