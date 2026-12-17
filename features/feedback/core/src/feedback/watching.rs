use eventsourcing::Agent;

use crate::about::Subject;
use crate::error::FeedbackError;
use crate::feedback::FeedbackCore;

impl FeedbackCore {
    /// Whether the agent watches the subject, so they are told of feedback given on it.
    pub async fn watching(&self, subject: &Subject, agent: &Agent) -> Result<bool, FeedbackError> {
        // TODO: answer from the watches kept, once they are
        _ = (subject, agent);

        Ok(false)
    }

    /// Starts watching the subject. Watching it already changes nothing.
    pub async fn watch(&self, subject: &Subject, agent: &Agent) -> Result<(), FeedbackError> {
        // TODO: keep the watch, once watches are kept
        _ = (subject, agent);

        Ok(())
    }

    /// Stops watching the subject. Not watching it changes nothing.
    pub async fn stop_watching(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<(), FeedbackError> {
        // TODO: forget the watch, once watches are kept
        _ = (subject, agent);

        Ok(())
    }
}
