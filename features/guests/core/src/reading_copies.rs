use std::sync::Arc;

use clock::Clock;
use readings_support::{
    KeepsReadingCopies, KnownReadingCopies, ReadingCopyNames, ReadingCopyOpenings,
};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::subject::{KnownSubject, ProjectLink, ReadingCopyLink, Subject};

/// What guests keeps of the reading copies: how it is written, and the parts it reads.
/// A link leads to a reading copy, so the copy's opening and name are what guests knows of its subject.
#[derive(Clone)]
pub struct ReadingCopyParts {
    pub kept: Arc<dyn KnownReadingCopies>,
    pub openings: Arc<dyn ReadingCopyOpenings>,
    pub names: Arc<dyn ReadingCopyNames>,
}

impl ReadingCopyParts {
    /// One store of what is kept of the reading copies, handed over as each part guests reads.
    pub fn of<T: KnownReadingCopies + ReadingCopyOpenings + ReadingCopyNames + 'static>(
        store: Arc<T>,
    ) -> Self {
        Self {
            kept: store.clone(),
            openings: store.clone(),
            names: store,
        }
    }

    /// What is known of a subject: the project it is of, and until when it is open.
    /// One whose opening was never heard of, or that is gone, is not known.
    pub(crate) async fn known(
        &self,
        subject: &Subject,
    ) -> Result<Option<KnownSubject>, GuestsError> {
        Ok(self
            .openings
            .opening_of(None, crate::reading_copies::copy_of(subject))
            .await?
            .map(|opening| KnownSubject {
                project: ProjectLink::from(opening.project.as_str()),
                open_until: opening.open_until,
            }))
    }

    /// The name a subject was last given; none if it was never heard of, or is gone.
    pub(crate) async fn name_of(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Option<String>, GuestsError> {
        Ok(self
            .names
            .name_of(within, crate::reading_copies::copy_of(subject))
            .await?)
    }

    /// The subjects known to have closed before a time, so the invitations to them have ended.
    pub(crate) async fn closed_before(
        &self,
        before: OffsetDateTime,
    ) -> Result<Vec<Subject>, GuestsError> {
        Ok(self
            .openings
            .closed_before(None, before)
            .await?
            .iter()
            .map(|copy| Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str())))
            .collect())
    }
}

/// The reading copy a subject is.
pub(crate) fn copy_of(subject: &Subject) -> &str {
    match subject {
        Subject::ReadingCopy(copy) => copy.as_str(),
    }
}

/// The reading copies tell guests what its links share, until when, and by what name.
impl KeepsReadingCopies for GuestsCore {
    type Refused = GuestsError;

    fn kept_reading_copies(&self) -> &dyn KnownReadingCopies {
        &*self.reading_copies.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
