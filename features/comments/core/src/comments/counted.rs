use crate::about::Subject;

/// How many comments a subject holds, as one who may see it counts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counted {
    pub subject: Subject,
    /// The comments submitted, done or not; on a comment, its replies.
    pub submitted: usize,
    /// The comments submitted and not done yet.
    pub not_done: usize,
    /// The asker's own drafts.
    pub your_drafts: usize,
}
