use crate::catalog::CataloguedFeedback;

/// Whether feedback given is still to be worked through, or done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Done,
}

impl Status {
    /// Whether a piece is pending or done as asked.
    pub fn holds(self, piece: &CataloguedFeedback) -> bool {
        piece.done == (self == Self::Done)
    }
}
