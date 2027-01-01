use std::fmt;
use std::fmt::{Debug, Formatter};
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::broadcast::{self, Receiver, Sender, error::RecvError};

const BACKLOG: usize = 256;

/// What a broadcaster's frames are sent on.
/// Each feature has its own type, named for whose changes it carries, for example `IdeaChanges(project)`.
pub trait Channel: Clone + PartialEq + Send + Sync + 'static {}

impl<T: Clone + PartialEq + Send + Sync + 'static> Channel for T {}

#[derive(Clone)]
struct Told<C> {
    channel: C,
    frame: Arc<str>,
}

/// Hands each frame sent on a channel to everyone listening on that channel.
/// It works in memory, per process.
/// A listener that falls too far behind is dropped, so it does not hold up the others.
pub struct Broadcaster<C> {
    told: Sender<Told<C>>,
}

/// The frames sent on some channels, starting from when the listening began.
pub struct Hearing<C> {
    channels: Vec<C>,
    told: Receiver<Told<C>>,
}

/// Frames one after another, whatever channel they arrive on.
/// Returns none once the listener fell behind, or once nobody sends any more.
#[async_trait]
pub trait Frames: Send {
    async fn next(&mut self) -> Option<Arc<str>>;
}

impl<C: Channel> Broadcaster<C> {
    pub fn new() -> Self {
        Self::holding(BACKLOG)
    }

    pub(crate) fn holding(backlog: usize) -> Self {
        Self {
            told: broadcast::channel(backlog).0,
        }
    }

    #[cfg(test)]
    pub(crate) fn listener_count(&self) -> usize {
        self.told.receiver_count()
    }

    pub fn tell(&self, channel: C, frame: String) {
        _ = self.told.send(Told {
            channel,
            frame: Arc::from(frame),
        });
    }

    pub fn hear(&self, channel: C) -> Hearing<C> {
        self.hear_any(vec![channel])
    }

    /// The frames sent on any of `channels`, so one follower hears what each of them carries, in the order told.
    pub fn hear_any(&self, channels: Vec<C>) -> Hearing<C> {
        Hearing {
            channels,
            told: self.told.subscribe(),
        }
    }
}

impl<C> Clone for Broadcaster<C> {
    fn clone(&self) -> Self {
        Self {
            told: self.told.clone(),
        }
    }
}

impl<C> Debug for Broadcaster<C> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Broadcaster").finish_non_exhaustive()
    }
}

impl<C: Channel> Default for Broadcaster<C> {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl<C: Channel> Frames for Hearing<C> {
    async fn next(&mut self) -> Option<Arc<str>> {
        loop {
            match self.told.recv().await {
                Ok(told) => {
                    if self.channels.contains(&told.channel) {
                        return Some(told.frame);
                    }
                }
                Err(RecvError::Lagged(_) | RecvError::Closed) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time;

    use super::*;

    async fn soon(hearing: &mut Hearing<&'static str>) -> Option<Arc<str>> {
        time::timeout(Duration::from_millis(100), hearing.next())
            .await
            .ok()
            .flatten()
    }

    #[tokio::test]
    async fn a_hearer_hears_only_what_is_told_about_its_own() {
        // given: someone hearing one channel
        let broadcaster = Broadcaster::new();
        let mut mine = broadcaster.hear("outline_1");

        // when: something is told on another channel and then on its own
        broadcaster.tell("outline_2", "theirs".to_owned());
        broadcaster.tell("outline_1", "mine".to_owned());

        // then: it hears only its own
        assert_eq!(soon(&mut mine).await.as_deref(), Some("mine"));
    }

    #[tokio::test]
    async fn a_hearer_of_several_channels_hears_each_of_them_and_no_other() {
        // given: someone hearing two channels
        let broadcaster = Broadcaster::new();
        let mut both = broadcaster.hear_any(vec!["project_1", "project_1:ada"]);

        // when: something is told on another channel, then on each of its own
        broadcaster.tell("project_1:bea", "bea's".to_owned());
        broadcaster.tell("project_1", "everyone's".to_owned());
        broadcaster.tell("project_1:ada", "ada's".to_owned());

        // then: it hears its own two, in the order told
        assert_eq!(soon(&mut both).await.as_deref(), Some("everyone's"));
        assert_eq!(soon(&mut both).await.as_deref(), Some("ada's"));
        assert_eq!(soon(&mut both).await, None);
    }

    #[tokio::test]
    async fn everyone_hearing_the_same_hears_it() {
        // given: two hearing the same channel
        let broadcaster = Broadcaster::new();
        let mut one = broadcaster.hear("outline_1");
        let mut other = broadcaster.hear("outline_1");

        // when: something is told on it
        broadcaster.tell("outline_1", "moved".to_owned());

        // then: both hear it
        assert_eq!(soon(&mut one).await.as_deref(), Some("moved"));
        assert_eq!(soon(&mut other).await.as_deref(), Some("moved"));
    }

    #[tokio::test]
    async fn what_was_told_before_anyone_listened_is_gone() {
        // given: something told before anyone listened
        let broadcaster = Broadcaster::new();
        broadcaster.tell("outline_1", "early".to_owned());

        // when: someone starts hearing
        let mut late = broadcaster.hear("outline_1");

        // then: it hears nothing
        assert_eq!(
            soon(&mut late).await,
            None,
            "a live channel says what happens now; catching up is a reload's job"
        );
    }

    #[tokio::test]
    async fn a_hearer_that_fell_behind_stops_hearing() {
        // given: a hearer on a broadcaster holding two frames
        let broadcaster = Broadcaster::holding(2);
        let mut slow = broadcaster.hear("outline_1");

        // when: three are told before it hears any
        for nth in 0..3 {
            broadcaster.tell("outline_1", nth.to_string());
        }

        // then: its hearing ends
        assert_eq!(
            slow.next().await,
            None,
            "frames it missed cannot be told again, so it ends and its client reloads"
        );
    }
}
