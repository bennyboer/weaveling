use crate::catalog::CataloguedComment;

/// Whether comments given are still to be worked through, or done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Done,
}

impl Status {
    /// Whether a piece is pending or done as asked.
    pub fn holds(self, piece: &CataloguedComment) -> bool {
        piece.done == (self == Self::Done)
    }
}
