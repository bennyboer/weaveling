use crate::error::FeedbackError;
use crate::feedback::limit;

/// In which order feedback submitted is listed, by when it was submitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Oldest,
    Newest,
}

/// One page of a listing: in which order, after which piece it goes on, and how many at most.
/// By default all of it, oldest first; never more than `COUNTED_AT_ONCE` at once when a page is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub order: Order,
    pub after: Option<String>,
    pub at_most: Option<usize>,
}

impl Page {
    /// Refuses a page of more than `COUNTED_AT_ONCE` pieces.
    pub(crate) fn assert_within_limit(&self) -> Result<(), FeedbackError> {
        limit::assert_within(self.at_most.unwrap_or_default())
    }
}
