use std::collections::HashMap;

use eventsourcing::Agent;

use crate::error::FeedbackError;
use crate::feedback::FeedbackCore;
use crate::link::{ProjectLink, ReadingCopyLink};

/// What was asked within one request, so each question is asked once however many pieces need its answer:
/// whether an agent may read a project, and whether one was let in to a reading copy.
#[derive(Debug, Default)]
pub(crate) struct AnsweredOnce {
    readers: HashMap<(Agent, ProjectLink), bool>,
    let_in: HashMap<(Agent, ReadingCopyLink), bool>,
}

impl FeedbackCore {
    /// Whether the agent may read the project, asked once within what is remembered.
    pub(crate) async fn may_read_as_remembered(
        &self,
        remembered: &mut AnsweredOnce,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, FeedbackError> {
        let asked = (agent.clone(), project.clone());
        if let Some(answered) = remembered.readers.get(&asked) {
            return Ok(*answered);
        }
        let answered = self.may_read(None, agent, project).await?;
        remembered.readers.insert(asked, answered);

        Ok(answered)
    }

    /// Whether the agent comes to a project as a guest, asked once within what is remembered:
    /// someone without an account always, an account where it may not read the project.
    pub(crate) async fn comes_as_a_guest_as_remembered(
        &self,
        remembered: &mut AnsweredOnce,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<bool, FeedbackError> {
        match agent {
            Agent::Guest(_) => Ok(true),
            Agent::Account(_) => Ok(!self
                .may_read_as_remembered(remembered, agent, project)
                .await?),
            Agent::Local | Agent::System => Ok(false),
        }
    }

    /// Whether a guest was let in to a reading copy, whether or not it is still open, asked once within what is remembered.
    pub(crate) async fn let_in_as_remembered(
        &self,
        remembered: &mut AnsweredOnce,
        guest: &Agent,
        copy: &ReadingCopyLink,
    ) -> Result<bool, FeedbackError> {
        let asked = (guest.clone(), copy.clone());
        if let Some(answered) = remembered.let_in.get(&asked) {
            return Ok(*answered);
        }
        let answered = self.let_in_to(guest, copy).await?;
        remembered.let_in.insert(asked, answered);

        Ok(answered)
    }
}
