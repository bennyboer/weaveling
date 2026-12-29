mod listening;

use std::error::Error;

use async_trait::async_trait;
use transactions::Transaction;

/// What a feature's core hears of the ideas: which project each idea was captured in.
///
/// The listener `projects_of_ideas_listener!` lays out calls this.
/// This way every feature hears it in the same way, and the compiler checks that each core handles it.
#[async_trait]
pub trait HearsIdeaProjects: Send + Sync {
    type Refused: Error + Send + Sync + 'static;

    /// The project an idea was captured in, as the ideas told it.
    async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), Self::Refused>;
}

/// The contract the listener of `ideas-support` hears, for the code that listener lays out.
#[doc(hidden)]
pub use ideas_contract as contract;
