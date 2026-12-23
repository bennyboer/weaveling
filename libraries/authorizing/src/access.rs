use std::fmt::{self, Debug, Formatter};
use std::future;
use std::sync::Arc;

use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};
use tokio::task::AbortHandle;

const BACKLOG: usize = 256;

/// Tells whoever watches a project's access that it changed.
/// Broadcast on a topic, a change told on one instance reaches the watches of every instance.
#[derive(Debug, Clone)]
pub struct AccessChanges {
    told: Sender<Arc<str>>,
    broadcast: Option<BroadcastChanges>,
}

#[derive(Clone)]
struct BroadcastChanges {
    broadcasting: Arc<dyn messaging::Broadcasting>,
    topic: messaging::Topic,
    _hearing: Arc<Hearing>,
}

struct Hearing(AbortHandle);

impl Drop for Hearing {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Debug for BroadcastChanges {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("BroadcastChanges")
            .field("topic", &self.topic)
            .finish_non_exhaustive()
    }
}

pub struct AccessWatch {
    project: Arc<str>,
    told: Option<Receiver<Arc<str>>>,
}

impl AccessChanges {
    /// Changes told to the watches of this instance alone.
    pub fn new() -> Self {
        Self {
            told: broadcast::channel(BACKLOG).0,
            broadcast: None,
        }
    }

    /// Changes broadcast on `topic`, and told to this instance's watches as they are heard there.
    /// It hears from when this returns, so wire it before anything is told.
    pub async fn broadcast_over(
        broadcasting: Arc<dyn messaging::Broadcasting>,
        topic: messaging::Topic,
    ) -> Result<Self, messaging::Unheard> {
        let mut heard = broadcasting.hear(topic).await?;
        let told = broadcast::channel(BACKLOG).0;
        let telling = told.clone();
        let hearing = tokio::spawn(async move {
            while let Some(project) = heard.next().await {
                if let Ok(project) = String::from_utf8(project) {
                    _ = telling.send(Arc::from(project));
                }
            }
        })
        .abort_handle();

        Ok(Self {
            told,
            broadcast: Some(BroadcastChanges {
                broadcasting,
                topic,
                _hearing: Arc::new(Hearing(hearing)),
            }),
        })
    }

    pub fn tell(&self, project: &str) {
        match &self.broadcast {
            Some(broadcast) => broadcast
                .broadcasting
                .broadcast(broadcast.topic, project.as_bytes().to_vec()),
            None => _ = self.told.send(Arc::from(project)),
        }
    }

    pub fn watch(&self, project: &str) -> AccessWatch {
        AccessWatch {
            project: Arc::from(project),
            told: Some(self.told.subscribe()),
        }
    }
}

impl Default for AccessChanges {
    fn default() -> Self {
        Self::new()
    }
}

impl AccessWatch {
    pub fn still() -> Self {
        Self {
            project: Arc::from(""),
            told: None,
        }
    }

    pub async fn changed(&mut self) {
        while let Some(told) = &mut self.told {
            match told.recv().await {
                Ok(project) => {
                    if project == self.project {
                        return;
                    }
                }
                Err(RecvError::Lagged(_)) => return,
                Err(RecvError::Closed) => self.told = None,
            }
        }
        future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time;

    use super::*;

    async fn heard(watch: &mut AccessWatch) -> bool {
        time::timeout(Duration::from_millis(50), watch.changed())
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn a_watch_hears_a_change_to_its_project_alone() {
        // given: a watch on one project
        let changes = AccessChanges::new();
        let mut loom = changes.watch("project_loom");

        // when: another project changes
        changes.tell("project_other");
        // then: the watch hears nothing
        assert!(!heard(&mut loom).await);

        // when: its own project changes
        changes.tell("project_loom");
        // then: the watch hears it
        assert!(heard(&mut loom).await);
    }

    #[tokio::test]
    async fn a_watch_that_fell_behind_takes_it_as_changed() {
        // given: a watch with room for one change
        let changes = AccessChanges {
            told: broadcast::channel(1).0,
            broadcast: None,
        };
        let mut loom = changes.watch("project_loom");

        // when: more changes come than it can hold
        changes.tell("project_other");
        changes.tell("project_other");

        // then: the watch hears a change
        assert!(
            heard(&mut loom).await,
            "what it missed may have been its own project, so it asks again"
        );
    }

    #[tokio::test]
    async fn a_still_watch_or_one_whose_changes_went_away_hears_nothing() {
        // given: a watch whose changes went away
        let changes = AccessChanges::new();
        let mut gone = changes.watch("project_loom");
        drop(changes);

        // then: neither it nor a still watch hears anything
        assert!(!heard(&mut AccessWatch::still()).await);
        assert!(!heard(&mut gone).await);
    }

    #[tokio::test]
    async fn a_change_told_on_one_instance_reaches_the_watches_of_every_instance() {
        // given: two instances' changes, broadcast over one topic, each with a watch on a project
        let broadcasting: Arc<dyn messaging::Broadcasting> =
            Arc::new(messaging::InProcessBroadcasting::new());
        let topic = messaging::Topic::named("access-changed");
        let first = AccessChanges::broadcast_over(broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        let second = AccessChanges::broadcast_over(broadcasting, topic)
            .await
            .expect("in process it is heard");
        let mut first_loom = first.watch("project_loom");
        let mut second_loom = second.watch("project_loom");

        // when: the first instance tells its project changed
        first.tell("project_loom");

        // then: both watches hear it
        assert!(heard(&mut first_loom).await);
        assert!(heard(&mut second_loom).await);
    }

    #[tokio::test]
    async fn broadcast_changes_gone_leave_their_watches_hearing_nothing() {
        // given: an instance's changes broadcast over a topic, with a watch, and its clone
        let broadcasting: Arc<dyn messaging::Broadcasting> =
            Arc::new(messaging::InProcessBroadcasting::new());
        let topic = messaging::Topic::named("access-changed");
        let changes = AccessChanges::broadcast_over(broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        let kept = changes.clone();
        let mut loom = changes.watch("project_loom");

        // when: one of them goes, and another instance tells a change
        drop(changes);
        let other = AccessChanges::broadcast_over(broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        other.tell("project_loom");

        // then: the watch still hears it, as the clone keeps hearing
        assert!(heard(&mut loom).await);

        // when: the clone goes too, and another change is told
        drop(kept);
        tokio::task::yield_now().await;
        other.tell("project_loom");

        // then: the watch hears nothing more
        assert!(!heard(&mut loom).await);
    }
}
