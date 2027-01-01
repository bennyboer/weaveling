use crate::comments::limit;
use crate::error::CommentsError;

/// In which order comments submitted are listed, by when it was submitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Oldest,
    Newest,
}

/// One page of a listing: in which order, after which piece it goes on, and how many at most.
/// By default all of it, oldest first, as the catalog reads it; whoever asks gets no more than `COUNTED_AT_ONCE` at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub order: Order,
    pub after: Option<String>,
    pub at_most: Option<usize>,
}

impl Page {
    /// Refuses a page of more than `COUNTED_AT_ONCE` pieces.
    pub(crate) fn assert_within_limit(&self) -> Result<(), CommentsError> {
        limit::assert_within(self.at_most.unwrap_or_default())
    }

    /// The page as whoever asks gets it: as many as asked, or `COUNTED_AT_ONCE` where they asked for no number.
    pub(crate) fn as_asked(&self) -> Self {
        Self {
            at_most: Some(self.at_most.unwrap_or(limit::COUNTED_AT_ONCE)),
            ..self.clone()
        }
    }
}
