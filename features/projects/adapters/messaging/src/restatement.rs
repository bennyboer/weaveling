use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use eventsourcing::Standing;
use messaging::{Message, RoutingKey};
use outbox::{Origin, Outbox};
use projects_contract::{ProjectRestatedDTO, RESTATED, RestatedStandingDTO};
use projects_core::{KIND, Project, ProjectsCore};
use rebuilds_support::{Failed, Rebuild};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

/// The name the projects' restatement runs under.
pub const PROJECT_RESTATEMENT: &str = "project-restatement";

/// The shape of the restatement. It keeps no list of its own, so it never runs by itself:
/// a feature's copy of the projects asks for it.
pub const PROJECT_RESTATEMENT_SHAPE: u32 = 0;

/// Tells every project the store holds again whole, on `state.project.restated`,
/// so each feature's copy of the projects is rebuilt from what it hears.
/// It keeps no list, so it walks only the projects the store holds.
pub struct ProjectRestatement {
    projects: ProjectsCore,
    outbox: Arc<dyn Outbox>,
    transactions: Arc<dyn Transactions>,
    clock: Arc<dyn Clock>,
}

impl ProjectRestatement {
    pub fn new(
        projects: ProjectsCore,
        outbox: Arc<dyn Outbox>,
        transactions: Arc<dyn Transactions>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            projects,
            outbox,
            transactions,
            clock,
        }
    }
}

#[async_trait]
impl Rebuild for ProjectRestatement {
    fn named(&self) -> &'static str {
        PROJECT_RESTATEMENT
    }

    fn listeners(&self) -> &'static [&'static str] {
        &[]
    }

    fn shape(&self) -> u32 {
        PROJECT_RESTATEMENT_SHAPE
    }

    async fn about(&self) -> Result<u64, Failed> {
        Ok(self.projects.catalogued_count().await?)
    }

    async fn streams_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<String>, Failed> {
        Ok(self
            .projects
            .project_ids_after(after, at_most)
            .await?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    async fn kept_after(&self, _after: Option<&str>, _at_most: u64) -> Result<Vec<String>, Failed> {
        Ok(Vec::new())
    }

    /// Tells the project again as it stands now. A project whose events are forgotten is told no more.
    async fn recatalogue(&self, id: &str) -> Result<(), Failed> {
        let Some(standing) = self.projects.standing_of(id).await? else {
            return Ok(());
        };
        let mut transaction: Transaction = self.transactions.begin().await?;
        self.outbox
            .enqueue_within(
                &mut transaction,
                Origin {
                    aggregate: id,
                    kind: KIND.as_str(),
                    version: Some(standing.version.count()),
                },
                &crate::restatement::message_of(id, &standing, self.clock.now()),
            )
            .await?;
        transaction.finish().await?;

        Ok(())
    }
}

/// The message that tells a project again as it stands.
fn message_of(id: &str, standing: &Standing<Project>, now: OffsetDateTime) -> Message {
    let project = &standing.state;
    let told = ProjectRestatedDTO {
        id: id.to_owned(),
        version: standing.version.count(),
        standing: if project.is_deleted() {
            RestatedStandingDTO::Deleted
        } else {
            RestatedStandingDTO::Kept {
                name: project.name().to_string(),
                in_the_trash: project.is_trashed(),
            }
        },
    };

    Message::opening(
        RoutingKey::parse(RESTATED).expect("the routing key of a restated project is plain"),
        serde_json::to_value(told).expect("a restated project is always written"),
        now,
    )
}
