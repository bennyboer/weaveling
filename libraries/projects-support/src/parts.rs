use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use transactions::Transaction;

use crate::ProjectsError;

/// The names projects go by.
#[async_trait]
pub trait ProjectNames: Send + Sync {
    /// The names of those projects asked for whose name is kept.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn names_of(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashMap<String, String>, ProjectsError>;

    /// The name of a project, if it is kept.
    async fn name_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<Option<String>, ProjectsError> {
        Ok(self.names_of(within, &[project]).await?.remove(project))
    }
}

/// Whether projects are in the trash.
#[async_trait]
pub trait ProjectTrash: Send + Sync {
    /// Those of the projects asked for that are in the trash.
    /// A project never heard of is not in the trash.
    /// A caller holding a transaction passes it, so the read sees what it wrote.
    async fn in_the_trash_among(
        &self,
        within: Option<&mut Transaction>,
        projects: &[&str],
    ) -> Result<HashSet<String>, ProjectsError>;

    /// Whether a project is in the trash.
    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, ProjectsError> {
        Ok(!self
            .in_the_trash_among(within, &[project])
            .await?
            .is_empty())
    }
}
