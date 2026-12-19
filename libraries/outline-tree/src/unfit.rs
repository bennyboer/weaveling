use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// Why a change does not fit an outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// The outline has no such section.
    NoSuchSection,
    /// The section is in the outline already.
    AlreadyThere,
    /// A section cannot be moved inside itself.
    WouldContainItself,
    /// There is nothing at that place to sit after.
    NoSuchNeighbour,
    /// What is to be detached is attached nowhere.
    NotAttached,
}

impl Display for Unfit {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchSection => "this outline has no such section",
            Self::AlreadyThere => "this section is already in the outline",
            Self::WouldContainItself => "a section cannot be moved inside itself",
            Self::NoSuchNeighbour => "there is nothing at that place to sit after",
            Self::NotAttached => "this is not attached in the outline",
        })
    }
}

impl Error for Unfit {}
