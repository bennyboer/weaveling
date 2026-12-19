/// A section as it stands in the outline.
/// A tree hands its sections out in reading order, each parent before its children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedSection<S, T, A> {
    pub section: S,
    /// The section it hangs under, or none for a section at the top.
    pub parent: Option<S>,
    pub title: T,
    /// The scenes and ideas attached to it, in the order they are read.
    pub attachments: Vec<A>,
}
