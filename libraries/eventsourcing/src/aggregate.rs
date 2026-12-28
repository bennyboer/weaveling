use std::collections::HashSet;
use std::fmt::{self, Display, Formatter};
use std::sync::{Mutex, OnceLock};

use crate::agent::Agent;
use crate::context::AggregateContext;
use crate::event::Event;
use crate::metadata::EventMetadata;
use crate::patch::Patch;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AggregateId(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AggregateType(&'static str);

pub trait Aggregate: Sized {
    type Command;
    type Event: Event;
    type Error: std::error::Error;

    const KIND: AggregateType;

    fn begin(command: Self::Command, agent: &Agent) -> Result<Vec<Self::Event>, Self::Error>;

    fn from_first(event: &Self::Event, metadata: &EventMetadata) -> Option<Self>;

    fn decide(
        &self,
        command: Self::Command,
        agent: &Agent,
    ) -> Result<Vec<Self::Event>, Self::Error>;

    fn apply(&mut self, event: &Self::Event, metadata: &EventMetadata);

    fn snapshot(&self) -> Self::Event;

    fn context(&self) -> AggregateContext {
        AggregateContext::default()
    }

    fn snapshot_after(&self) -> Option<u32> {
        Some(100)
    }

    /// Whether the aggregate has ended for good, such as once it was deleted, discarded or retired.
    /// The service marks when it ended, so its feature can forget the whole stream `ENDED_KEPT_FOR` later.
    /// An aggregate that comes back is marked as going on again.
    fn has_ended(&self) -> bool {
        false
    }

    fn patches() -> Vec<Patch<Self::Event>> {
        Vec::new()
    }
}

impl AggregateId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for AggregateId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for AggregateId {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for AggregateId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl AggregateType {
    pub const fn of(named: &'static str) -> Self {
        Self(named)
    }

    /// The kind of a name read back from where it was written, as a snapshot.
    /// Each name is kept once for as long as the process runs,
    /// so reading the same names again keeps nothing more.
    pub fn read(named: &str) -> Self {
        static NAMES: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
        let mut names = NAMES
            .get_or_init(Mutex::default)
            .lock()
            .expect("nothing panics holding the names of kinds");
        if let Some(name) = names.get(named) {
            return Self(name);
        }
        let name: &'static str = Box::leak(named.to_owned().into_boxed_str());
        names.insert(name);

        Self(name)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl Display for AggregateType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: AggregateType = AggregateType::of("sample");

    #[test]
    fn a_kind_read_back_from_its_name_is_the_kind_of_that_name() {
        // when: a kind is read back from its name, twice
        let read = AggregateType::read("sample");
        let read_again = AggregateType::read(&String::from("sample"));

        // then: it is the kind of that name
        assert_eq!(read, SAMPLE);
        // and: the name is kept only once
        assert!(std::ptr::eq(read.as_str(), read_again.as_str()));
    }

    #[test]
    fn an_aggregate_type_is_nameable_at_compile_time() {
        // expect: a kind reads as its name
        assert_eq!(SAMPLE.as_str(), "sample");
        assert_eq!(SAMPLE.to_string(), "sample");
    }

    #[test]
    fn two_kinds_of_aggregate_are_not_the_same() {
        // expect: kinds of different names differ
        assert_ne!(SAMPLE, AggregateType::of("board"));
    }

    #[test]
    fn an_aggregate_id_keeps_whatever_the_feature_gave_it() {
        // when: an id is made of whatever a feature gave
        let id = AggregateId::from("idea_019a4f2b");

        // then: it reads back as given
        assert_eq!(id.as_str(), "idea_019a4f2b");
        assert_eq!(id.to_string(), "idea_019a4f2b");
    }
}
