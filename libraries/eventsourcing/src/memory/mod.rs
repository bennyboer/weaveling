mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;
mod store;

pub use snapshotted::SnapshottedEvents;
pub use store::InMemoryEventStore;
