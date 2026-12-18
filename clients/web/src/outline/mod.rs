mod dragging;
pub mod in_view;
/// What the outline page intends to change in the outline, and how it is sent.
mod intent;
pub mod model;
/// The scenes and ideas placed in a section of the outline page.
mod placed;
pub mod project_outline;
#[cfg(test)]
mod project_outline_tests;
mod row;
pub mod service;
pub mod tree;
/// What waits beside the manuscript on the outline page, not placed yet.
mod waiting;
