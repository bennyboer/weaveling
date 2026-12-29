mod access;

use std::collections::BTreeSet;
use std::error::Error;

use async_trait::async_trait;
use eventsourcing::Agent;
use thiserror::Error;
use transactions::Transaction;

pub use access::{AccessChanges, AccessWatch};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Act {
    Read,
    Write,
    Manage,
    Restore,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Readable {
    Everything,
    Only(BTreeSet<String>),
}

/// What an agent may do about an act in a project, as one answer a feature turns into its own refusals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The agent may do the act.
    Allowed,
    /// The agent may read the project, but not do the act.
    ReadOnly,
    /// The agent may not even read the project, so for them it is not there.
    NotThere,
}

#[derive(Debug, Error)]
pub enum AuthorizerError {
    #[error("who may do what could not be asked")]
    Unreachable(#[source] Box<dyn Error + Send + Sync>),
}

impl AuthorizerError {
    /// Who may do what could not be asked, for whatever reason the store gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Unreachable(Box::new(failure))
    }
}

#[async_trait]
pub trait Authorizer: Send + Sync {
    /// Whether the agent may do the act in the project.
    /// A caller that holds a transaction passes it, so the answer is read in it and needs no second connection.
    /// An authorizer that keeps nothing in a store ignores it.
    async fn may(
        &self,
        within: Option<&mut Transaction>,
        agent: &Agent,
        act: Act,
        project: &str,
    ) -> Result<bool, AuthorizerError>;

    async fn readable_by(&self, agent: &Agent) -> Result<Readable, AuthorizerError>;

    /// Whether the agent may do the act in the project, may only read it, or may not see it at all.
    /// It is read in the transaction given, if any, as `may` reads it.
    async fn verdict(
        &self,
        mut within: Option<&mut Transaction>,
        agent: &Agent,
        act: Act,
        project: &str,
    ) -> Result<Verdict, AuthorizerError> {
        if self.may(within.as_deref_mut(), agent, act, project).await? {
            return Ok(Verdict::Allowed);
        }
        if act != Act::Read && self.may(within, agent, Act::Read, project).await? {
            return Ok(Verdict::ReadOnly);
        }

        Ok(Verdict::NotThere)
    }

    /// Whether the agent runs the instance.
    /// By default nobody does.
    async fn operates(&self, _agent: &Agent) -> Result<bool, AuthorizerError> {
        Ok(false)
    }

    fn access_changed(&self, _project: &str) {}

    fn watch_access(&self, _project: &str) -> AccessWatch {
        AccessWatch::still()
    }
}

#[derive(Debug, Default)]
pub struct AllowingEverything;

#[async_trait]
impl Authorizer for AllowingEverything {
    async fn may(
        &self,
        _within: Option<&mut Transaction>,
        _agent: &Agent,
        _act: Act,
        _project: &str,
    ) -> Result<bool, AuthorizerError> {
        Ok(true)
    }

    async fn readable_by(&self, _agent: &Agent) -> Result<Readable, AuthorizerError> {
        Ok(Readable::Everything)
    }

    async fn operates(&self, _agent: &Agent) -> Result<bool, AuthorizerError> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use transactions::{InMemoryTransactions, Transactions};

    #[tokio::test]
    async fn where_one_person_does_the_work_they_may_do_everything() {
        // expect: every agent may do every act, read everything and run the instance
        for agent in [
            Agent::Local,
            Agent::System,
            Agent::Account("account_ada".into()),
        ] {
            for act in [Act::Read, Act::Write, Act::Manage, Act::Restore] {
                assert!(
                    AllowingEverything
                        .may(None, &agent, act, "project_1")
                        .await
                        .expect("nothing to ask")
                );
            }
            assert_eq!(
                AllowingEverything
                    .readable_by(&agent)
                    .await
                    .expect("nothing to ask"),
                Readable::Everything
            );
            assert!(
                AllowingEverything
                    .operates(&agent)
                    .await
                    .expect("nothing to ask")
            );
        }
    }

    /// Lets every agent read the one project, and nobody do anything else.
    struct ReadingOnly;

    #[async_trait]
    impl Authorizer for ReadingOnly {
        async fn may(
            &self,
            _within: Option<&mut Transaction>,
            _agent: &Agent,
            act: Act,
            project: &str,
        ) -> Result<bool, AuthorizerError> {
            Ok(act == Act::Read && project == "project_1")
        }

        async fn readable_by(&self, _agent: &Agent) -> Result<Readable, AuthorizerError> {
            Ok(Readable::Only(BTreeSet::from(["project_1".to_owned()])))
        }
    }

    #[tokio::test]
    async fn a_verdict_tells_allowed_read_only_and_not_there_apart() {
        // given: an agent who may only read one project
        let agent = Agent::Account("account_ada".into());

        // expect: reading it is allowed
        assert_eq!(
            ReadingOnly
                .verdict(None, &agent, Act::Read, "project_1")
                .await
                .expect("nothing to ask"),
            Verdict::Allowed
        );
        // and: writing in it is refused as read only
        assert_eq!(
            ReadingOnly
                .verdict(None, &agent, Act::Write, "project_1")
                .await
                .expect("nothing to ask"),
            Verdict::ReadOnly
        );
        // and: any other project is not there, for reading and writing alike
        assert_eq!(
            ReadingOnly
                .verdict(None, &agent, Act::Read, "project_2")
                .await
                .expect("nothing to ask"),
            Verdict::NotThere
        );
        assert_eq!(
            ReadingOnly
                .verdict(None, &agent, Act::Write, "project_2")
                .await
                .expect("nothing to ask"),
            Verdict::NotThere
        );
    }

    #[tokio::test]
    async fn a_verdict_read_in_a_transaction_tells_the_same_apart() {
        // given: an agent who may only read one project
        let agent = Agent::Account("account_ada".into());
        // and: a transaction to read in
        let mut transaction = InMemoryTransactions::new()
            .begin()
            .await
            .expect("beginning should succeed");

        // expect: reading it is allowed, writing in it read only, and any other project not there
        for (act, project, verdict) in [
            (Act::Read, "project_1", Verdict::Allowed),
            (Act::Write, "project_1", Verdict::ReadOnly),
            (Act::Read, "project_2", Verdict::NotThere),
            (Act::Write, "project_2", Verdict::NotThere),
        ] {
            assert_eq!(
                ReadingOnly
                    .verdict(Some(&mut transaction), &agent, act, project)
                    .await
                    .expect("nothing to ask"),
                verdict,
                "{act:?} in {project}"
            );
        }
    }
}
