/// An outline, its sections and what is attached to them, and the changes told of it.
mod outline;
/// How an outline takes in an event told of it.
mod taken_in;
#[cfg(test)]
mod taken_in_tests;

pub use outline::{
    Attachment, Outline, OutlineChange, OutlineId, Section, SectionChange, SectionId, to_attachment,
};
