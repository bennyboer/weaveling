use std::sync::{Arc, Mutex};

use live_contract::FrameDTO;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::task::AbortHandle;

use crate::{Broadcaster, Channel};

/// Sends frames that it numbers itself, for changes that carry no published version.
/// Broadcast on a topic, what it tells reaches the teller on every instance,
/// and each numbers what it hears itself, so the frames of one socket stay in order.
pub struct Teller<C> {
    numbering: Arc<Numbering<C>>,
    broadcast: Option<Broadcast<C>>,
    reading: tokio::sync::Mutex<()>,
}

struct Numbering<C> {
    broadcaster: Broadcaster<C>,
    told: Mutex<u64>,
}

type Broadcasts<C> = Box<dyn Fn(C, &str, Value) + Send + Sync>;

struct Broadcast<C> {
    broadcasts: Broadcasts<C>,
    hearing: AbortHandle,
}

#[derive(Serialize, Deserialize)]
struct Told<C> {
    channel: C,
    of: String,
    event: Value,
}

impl<C: Channel> Teller<C> {
    /// A teller whose frames reach the sockets of this instance alone.
    pub fn new(broadcaster: Broadcaster<C>) -> Self {
        Self {
            numbering: Arc::new(Numbering {
                broadcaster,
                told: Mutex::new(0),
            }),
            broadcast: None,
            reading: tokio::sync::Mutex::new(()),
        }
    }

    /// A teller that broadcasts what it tells on `topic`, and tells its sockets what it hears there.
    /// It hears from when this returns, so wire it before anything is told.
    pub async fn broadcast_over(
        broadcaster: Broadcaster<C>,
        broadcasting: Arc<dyn messaging::Broadcasting>,
        topic: messaging::Topic,
    ) -> Result<Self, messaging::Unheard>
    where
        C: Serialize + DeserializeOwned,
    {
        let mut heard = broadcasting.hear(topic).await?;
        let numbering = Arc::new(Numbering {
            broadcaster,
            told: Mutex::new(0),
        });
        let hearing_numbering = numbering.clone();
        let hearing = tokio::spawn(async move {
            while let Some(told) = heard.next().await {
                match serde_json::from_slice::<Told<C>>(&told) {
                    Ok(told) => hearing_numbering.tell(told.channel, &told.of, told.event),
                    Err(why) => {
                        tracing::warn!(%topic, error = %why, "what was heard is no telling, so it is let go by");
                    }
                }
            }
        })
        .abort_handle();
        let broadcasts: Broadcasts<C> = Box::new(move |channel, of, event| {
            let told = Told {
                channel,
                of: of.to_owned(),
                event,
            };
            broadcasting.broadcast(
                topic,
                serde_json::to_vec(&told)
                    .expect("what is told is plain data and cannot fail to serialize"),
            );
        });

        Ok(Self {
            numbering,
            broadcast: Some(Broadcast {
                broadcasts,
                hearing,
            }),
            reading: tokio::sync::Mutex::new(()),
        })
    }

    pub fn tell(&self, channel: C, of: &str, event: impl Serialize) {
        let event = serde_json::to_value(event)
            .expect("what is told is plain data and cannot fail to serialize");
        match &self.broadcast {
            Some(broadcast) => (broadcast.broadcasts)(channel, of, event),
            None => self.numbering.tell(channel, of, event),
        }
    }

    /// Sends what `read` finds, reading one at a time.
    /// So a state read before a newer change is sent before that change, not after it.
    /// Sends nothing when `read` finds nothing.
    pub async fn tell_latest<E: Serialize>(
        &self,
        channel: C,
        of: &str,
        read: impl Future<Output = Option<E>>,
    ) {
        let _reading = self.reading.lock().await;
        if let Some(event) = read.await {
            self.tell(channel, of, event);
        }
    }
}

impl<C> Drop for Teller<C> {
    fn drop(&mut self) {
        if let Some(broadcast) = &self.broadcast {
            broadcast.hearing.abort();
        }
    }
}

impl<C: Channel> Numbering<C> {
    fn tell(&self, channel: C, of: &str, event: Value) {
        let mut told = self.told.lock().expect("the count is never poisoned");
        *told += 1;
        let version = *told;

        self.broadcaster.tell(
            channel,
            serde_json::to_string(&FrameDTO {
                of: Some(of.to_owned()),
                version,
                at: None,
                event,
            })
            .expect("a frame is plain data and cannot fail to serialize"),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use serde_json::{Value, json};
    use tokio::time;

    use super::*;
    use crate::Frames;

    #[tokio::test]
    async fn each_telling_says_what_it_is_of_and_is_newer_than_the_last() {
        // given: someone hearing a project
        let broadcaster = Broadcaster::new();
        let mut hearing = broadcaster.hear("project_1");
        let teller = Teller::new(broadcaster);

        // when: two things in it are told
        teller.tell("project_1", "scene_1", json!({ "words": 42 }));
        teller.tell("project_1", "scene_2", json!({ "words": 7 }));

        // then: each says what it is of, at a newer version than the last
        let mut told = Vec::new();
        for _ in 0..2 {
            let frame = time::timeout(Duration::from_millis(100), hearing.next())
                .await
                .expect("told at once")
                .expect("the broadcaster still tells");
            told.push(serde_json::from_str::<Value>(&frame).expect("a frame is JSON"));
        }

        assert_eq!(
            told,
            vec![
                json!({ "of": "scene_1", "version": 1, "event": { "words": 42 } }),
                json!({ "of": "scene_2", "version": 2, "event": { "words": 7 } }),
            ]
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_is_told_last_is_never_older_than_what_was_told_before() {
        // given: someone hearing a project
        let broadcaster = Broadcaster::new();
        let mut hearing = broadcaster.hear("project_1");
        let teller = Arc::new(Teller::new(broadcaster));
        // and: a kept value
        let kept = Arc::new(AtomicU64::new(1));

        // when: a slow reading of it begins
        let slow = tokio::spawn({
            let (teller, kept) = (teller.clone(), kept.clone());
            async move {
                teller
                    .tell_latest("project_1", "scene_1", async {
                        let read = kept.load(Ordering::SeqCst);
                        time::sleep(Duration::from_millis(50)).await;
                        Some(json!({ "title": read }))
                    })
                    .await;
            }
        });
        time::sleep(Duration::from_millis(10)).await;
        // and: the value changes and is read and told before the slow reading ends
        kept.store(2, Ordering::SeqCst);
        teller
            .tell_latest("project_1", "scene_1", async {
                Some(json!({ "title": kept.load(Ordering::SeqCst) }))
            })
            .await;
        slow.await.expect("the slow telling finishes");

        // then: the older reading is told before the newer one
        let mut told = Vec::new();
        for _ in 0..2 {
            let frame = time::timeout(Duration::from_millis(100), hearing.next())
                .await
                .expect("told at once")
                .expect("the broadcaster still tells");
            let frame = serde_json::from_str::<Value>(&frame).expect("a frame is JSON");
            told.push(json!([frame["version"], frame["event"]["title"]]));
        }

        assert_eq!(
            told,
            vec![json!([1, 1]), json!([2, 2])],
            "a reading begun before a newer change is told before the reading of it, never after"
        );
    }

    async fn next_frame(hearing: &mut crate::Hearing<String>) -> Option<Value> {
        let frame = time::timeout(Duration::from_millis(100), hearing.next())
            .await
            .ok()??;

        Some(serde_json::from_str(&frame).expect("a frame is JSON"))
    }

    #[tokio::test]
    async fn what_one_instance_tells_reaches_the_sockets_of_every_instance() {
        // given: two instances, each with its own sockets and teller, broadcast over one topic
        let broadcasting: Arc<dyn messaging::Broadcasting> =
            Arc::new(messaging::InProcessBroadcasting::new());
        let topic = messaging::Topic::named("scene-changes");
        let (first, second) = (Broadcaster::new(), Broadcaster::new());
        let mut first_hearing = first.hear("project_1".to_owned());
        let mut second_hearing = second.hear("project_1".to_owned());
        let first_teller = Teller::broadcast_over(first, broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        let _second_teller = Teller::broadcast_over(second, broadcasting, topic)
            .await
            .expect("in process it is heard");

        // when: the first instance tells a change
        first_teller.tell("project_1".to_owned(), "scene_1", json!({ "words": 42 }));

        // then: the sockets of both instances are told
        for hearing in [&mut first_hearing, &mut second_hearing] {
            assert_eq!(
                next_frame(hearing).await,
                Some(json!({ "of": "scene_1", "version": 1, "event": { "words": 42 } }))
            );
        }
    }

    #[tokio::test]
    async fn each_instance_numbers_what_it_hears_itself() {
        // given: an instance that told its sockets two changes before the topic was broadcast over
        let broadcasting: Arc<dyn messaging::Broadcasting> =
            Arc::new(messaging::InProcessBroadcasting::new());
        let topic = messaging::Topic::named("scene-changes");
        let (first, second) = (Broadcaster::new(), Broadcaster::new());
        let mut first_hearing = first.hear("project_1".to_owned());
        let mut second_hearing = second.hear("project_1".to_owned());
        let first_teller = Teller::broadcast_over(first, broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        first_teller.tell("project_1".to_owned(), "scene_1", json!({ "words": 1 }));
        first_teller.tell("project_1".to_owned(), "scene_1", json!({ "words": 2 }));
        next_frame(&mut first_hearing).await;
        next_frame(&mut first_hearing).await;
        // and: a second instance hearing from now on
        let _second_teller = Teller::broadcast_over(second, broadcasting, topic)
            .await
            .expect("in process it is heard");

        // when: a third change is told
        first_teller.tell("project_1".to_owned(), "scene_1", json!({ "words": 3 }));

        // then: each instance numbers it by what its own sockets were told
        assert_eq!(
            next_frame(&mut first_hearing)
                .await
                .map(|f| f["version"].clone()),
            Some(json!(3))
        );
        assert_eq!(
            next_frame(&mut second_hearing)
                .await
                .map(|f| f["version"].clone()),
            Some(json!(1))
        );
    }

    #[tokio::test]
    async fn a_teller_dropped_tells_its_sockets_nothing_more() {
        // given: two instances broadcast over one topic
        let broadcasting: Arc<dyn messaging::Broadcasting> =
            Arc::new(messaging::InProcessBroadcasting::new());
        let topic = messaging::Topic::named("scene-changes");
        let (first, second) = (Broadcaster::new(), Broadcaster::new());
        let mut second_hearing = second.hear("project_1".to_owned());
        let first_teller = Teller::broadcast_over(first, broadcasting.clone(), topic)
            .await
            .expect("in process it is heard");
        let second_teller = Teller::broadcast_over(second, broadcasting, topic)
            .await
            .expect("in process it is heard");

        // when: the second teller is dropped, and the first tells a change
        drop(second_teller);
        tokio::task::yield_now().await;
        first_teller.tell("project_1".to_owned(), "scene_1", json!({ "words": 42 }));

        // then: the second instance's sockets are not told
        assert_eq!(next_frame(&mut second_hearing).await, None);
    }
}
