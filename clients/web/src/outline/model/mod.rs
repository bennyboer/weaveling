/// An outline, its sections and what is attached to them, and the changes told of it.
mod outline;
/// How an outline takes in an event told of it.
mod taken_in;
#[cfg(test)]
mod taken_in_tests;

pub use outline::{
    Attachment, Outline, OutlineChange, OutlineId, Section, SectionChange, SectionId, Sections,
    ideas_in, scenes_in, to_attachment,
};
