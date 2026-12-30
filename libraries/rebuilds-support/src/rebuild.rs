use std::error::Error;

use async_trait::async_trait;

/// Why one step of a rebuild failed, as the list tells it.
pub type Failed = Box<dyn Error + Send + Sync>;

/// A list a feature keeps from what it hears, which it can rebuild from the event streams it owns.
///
/// A rebuild walks every id, in the order of their bytes, that has a stream or an entry in the list.
/// It writes each entry whole again from the latest state of its stream, or forgets an entry whose stream is gone.
#[async_trait]
pub trait Rebuild: Send + Sync {
    /// The list's own name, such as `scene-catalog`.
    fn named(&self) -> &'static str;

    /// The listeners that keep the list from what they hear, such as `catalogue-scene`.
    /// A finished rebuild lets go of the refusals they gave up before it started.
    fn listeners(&self) -> &'static [&'static str];

    /// The shape the list has in this version.
    /// Raising it rebuilds the list by itself, once the version runs.
    fn shape(&self) -> u32;

    /// About how many entries the list keeps, to tell how far a rebuild is.
    async fn about(&self) -> Result<u64, Failed>;

    /// The ids of the streams the list is rebuilt from that come after `after`, at most `at_most` of them,
    /// in the order of their bytes.
    async fn streams_after(&self, after: Option<&str>, at_most: u64)
    -> Result<Vec<String>, Failed>;

    /// The ids of the entries the list keeps that come after `after`, at most `at_most` of them,
    /// in the order of their bytes.
    async fn kept_after(&self, after: Option<&str>, at_most: u64) -> Result<Vec<String>, Failed>;

    /// Writes the entry of one id whole again from the latest state of its stream.
    /// An entry whose stream is gone, or whose aggregate was deleted, is forgotten.
    async fn recatalogue(&self, id: &str) -> Result<(), Failed>;
}

/// A list that copies what another feature owns, such as the names of the projects.
///
/// A copy may not read the owner's streams, so it is rebuilt by the owner telling everything again.
/// It asks the owner's restatement to run, waits, and is up to date once that restatement finished.
/// What the owner tells again reaches the copy's listeners like any other update.
pub trait RestatedCopy: Send + Sync {
    /// The list's own name, such as `guest-project-names`.
    fn named(&self) -> &'static str;

    /// The listeners that keep the list from what they hear.
    fn listeners(&self) -> &'static [&'static str];

    /// The shape the list has in this version.
    /// Raising it rebuilds the list by itself, once the version runs.
    fn shape(&self) -> u32;

    /// The feature that owns what the list copies, such as `projects`.
    fn owner(&self) -> &'static str;

    /// The owner's list that tells everything again, such as `project-restatement`.
    fn restatement(&self) -> &'static str;
}
