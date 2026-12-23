use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::broadcast::{self, Sender, error::RecvError};

use crate::broadcasting::{Broadcasting, Heard, Topic, Unheard};

const BACKLOG: usize = 1_024;

/// Broadcasts within the process, for one instance.
/// A hearing that falls too far behind loses what it missed.
#[derive(Clone)]
pub struct InProcessBroadcasting {
    broadcast: Sender<(Topic, Arc<[u8]>)>,
}

impl InProcessBroadcasting {
    pub fn new() -> Self {
        Self {
            broadcast: broadcast::channel(BACKLOG).0,
        }
    }
}

impl Default for InProcessBroadcasting {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Broadcasting for InProcessBroadcasting {
    fn broadcast(&self, topic: Topic, told: Vec<u8>) {
        _ = self.broadcast.send((topic, Arc::from(told)));
    }

    async fn hear(&self, topic: Topic) -> Result<Heard, Unheard> {
        let heard =
            futures_util::stream::unfold(self.broadcast.subscribe(), move |mut heard| async move {
                loop {
                    match heard.recv().await {
                        Ok((on, told)) if on == topic => return Some((told.to_vec(), heard)),
                        Ok(_) | Err(RecvError::Lagged(_)) => continue,
                        Err(RecvError::Closed) => return None,
                    }
                }
            });

        Ok(Heard::from_stream(heard))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    async fn next(heard: &mut Heard) -> Option<Vec<u8>> {
        tokio::time::timeout(Duration::from_millis(50), heard.next())
            .await
            .ok()
            .flatten()
    }

    #[tokio::test]
    async fn what_is_broadcast_on_a_topic_reaches_everyone_hearing_it_in_order() {
        // given: two hearing the same topic, and one another topic
        let broadcasting = InProcessBroadcasting::new();
        let given = Topic::named("feedback-given");
        let mut first = broadcasting
            .hear(given)
            .await
            .expect("in process it is heard");
        let mut second = broadcasting
            .hear(given)
            .await
            .expect("in process it is heard");
        let mut other = broadcasting
            .hear(Topic::named("access-changed"))
            .await
            .expect("in process it is heard");

        // when: two things are broadcast on the topic
        broadcasting.broadcast(given, b"one".to_vec());
        broadcasting.broadcast(given, b"two".to_vec());

        // then: both hearing it hear them in order
        for heard in [&mut first, &mut second] {
            assert_eq!(next(heard).await, Some(b"one".to_vec()));
            assert_eq!(next(heard).await, Some(b"two".to_vec()));
        }
        // and: the other topic hears nothing
        assert_eq!(next(&mut other).await, None);
    }

    #[tokio::test]
    async fn what_was_broadcast_before_the_hearing_began_is_not_heard() {
        // given: something broadcast before anyone hears
        let broadcasting = InProcessBroadcasting::new();
        let given = Topic::named("feedback-given");
        broadcasting.broadcast(given, b"early".to_vec());

        // when: the hearing begins, and something more is broadcast
        let mut heard = broadcasting
            .hear(given)
            .await
            .expect("in process it is heard");
        broadcasting.broadcast(given, b"late".to_vec());

        // then: only what came after is heard
        assert_eq!(next(&mut heard).await, Some(b"late".to_vec()));
        assert_eq!(next(&mut heard).await, None);
    }

    #[test]
    #[should_panic(expected = "only lowercase letters, digits and hyphens")]
    fn a_topic_named_with_a_dot_is_a_mistake() {
        Topic::named("feedback.given");
    }

    #[test]
    #[should_panic(expected = "only lowercase letters, digits and hyphens")]
    fn a_topic_of_someone_named_with_a_dot_is_a_mistake() {
        Topic::named("access").of("ideas.scenes");
    }

    #[tokio::test]
    async fn the_same_kind_of_topic_of_two_features_is_heard_apart() {
        // given: the access topic of two features, each heard
        let broadcasting = InProcessBroadcasting::new();
        let (ideas, scenes) = (
            Topic::named("access").of("ideas"),
            Topic::named("access").of("scenes"),
        );
        let mut of_ideas = broadcasting
            .hear(ideas)
            .await
            .expect("in process it is heard");
        let mut of_scenes = broadcasting
            .hear(scenes)
            .await
            .expect("in process it is heard");

        // when: something is broadcast on the topic of ideas
        broadcasting.broadcast(ideas, b"project_loom".to_vec());

        // then: only the topic of ideas hears it
        assert_eq!(next(&mut of_ideas).await, Some(b"project_loom".to_vec()));
        assert_eq!(next(&mut of_scenes).await, None);
        // and: each says whose it is
        assert_eq!(ideas.to_string(), "access.ideas");
        assert_eq!(Topic::named("access").to_string(), "access");
    }
}
