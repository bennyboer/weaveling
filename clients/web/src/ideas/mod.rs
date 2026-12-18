pub mod followed;
/// One idea as the inspector shows it, and where it appears.
pub mod idea_inspector;
pub mod inspector;
pub mod model;
#[cfg(test)]
mod model_tests;
/// The places an idea appears in, each named as the inspector shows it.
pub mod places;
pub mod pool;
pub mod service;
pub mod working;
mod written;
#[cfg(test)]
mod written_tests;
