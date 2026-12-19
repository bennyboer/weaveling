/// A section as it stands in the outline: where it hangs, its title and what is attached to it.
mod placed;
/// The sections of an outline as a tree, and the rules for changing it.
mod tree;
/// Why a change does not fit an outline.
mod unfit;

#[cfg(test)]
mod tree_tests;

pub use placed::PlacedSection;
pub use tree::Tree;
pub use unfit::Unfit;
