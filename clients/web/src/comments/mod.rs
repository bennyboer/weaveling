pub mod column;
/// What a comment says, as it is drawn wherever it is shown.
pub mod comment_shown;
pub mod composer;
pub mod followed;
pub mod inspected;
/// A comment begun on the live work, in a box beside its passage or in the inspector, kept at once.
pub mod live_work;
pub mod marks;
pub mod mentioning;
pub mod model;
pub mod page;
pub mod pending;
/// A comment as it is shown wherever it is: who wrote it and when, what it is about,
/// its done mark, and what leads to it or deletes it.
pub mod piece_shown;
/// Who sees a comment, as it is chosen where one is begun, and the picker narrowing comments to it.
pub mod seen_by;
pub mod service;
pub mod thread;
/// A member's comment going into the project's trash, told with a toast that undoes it.
pub(crate) mod trashing;
pub mod under_the_mark;
pub mod view;
pub mod watching;
