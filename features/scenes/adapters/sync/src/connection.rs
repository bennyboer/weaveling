use std::collections::HashMap;
use std::future;
use std::sync::Arc;

use authorizing::AccessWatch;
use eventsourcing::Agent;
use futures_util::future::select_all;
use scenes_core::{Access, SceneId, ScenesError, StoreError};
use tokio::sync::mpsc::UnboundedSender;
use tracing::warn;

use crate::envelope::Envelope;
use crate::live_scenes::{LiveSceneError, LiveScenes, Presence};
use crate::peer::Peer;
use crate::protocol::Message;

/// How many scenes one connection joins at once.
/// The book view joins every scene near the window, which with many short scenes can be more than
/// a hundred, so this leaves room for a book of very short scenes on a very tall screen.
pub const MOST_JOINED: usize = 500;

pub struct Connection {
    live: LiveScenes,
    agent: Agent,
    to_client: UnboundedSender<Vec<u8>>,
    joined: HashMap<String, Joined>,
}

struct Joined {
    peer: Peer,
    present: Presence,
    access: Access,
    watch: AccessWatch,
}

impl Drop for Joined {
    fn drop(&mut self) {
        self.present.scene().farewell(self.peer.id());
    }
}

impl Connection {
    pub fn new(live: LiveScenes, agent: Agent, to_client: UnboundedSender<Vec<u8>>) -> Self {
        Self {
            live,
            agent,
            to_client,
            joined: HashMap::new(),
        }
    }

    pub async fn hear(&mut self, bytes: &[u8]) {
        self.hear_all(&[bytes]).await;
    }

    /// Hears envelopes that arrived together, one after another.
    /// Each edit reaches the scene and the others in it at once,
    /// but the edits are stored together, once for each scene:
    /// before a question about what the server has, before anything else, and at the end.
    /// So an answer still means that everything sent before the question is stored.
    pub async fn hear_all<B: AsRef<[u8]>>(&mut self, all: &[B]) {
        let mut unstored = Unstored::default();
        for bytes in all {
            match Envelope::decode(bytes.as_ref()) {
                Ok(Envelope::Carry { scene, frame }) => {
                    self.carry(&scene, &frame, &mut unstored).await
                }
                envelope => {
                    self.store(&mut unstored).await;
                    match envelope {
                        Ok(Envelope::Join(scene)) => self.join(scene).await,
                        Ok(Envelope::Leave(scene)) => {
                            self.joined.remove(&scene);
                        }
                        Ok(Envelope::Carry { .. }) => {}
                        Ok(Envelope::Refused(scene)) => {
                            warn!(%scene, "a client sent what only the server sends");
                        }
                        Err(problem) => warn!(%problem, "ignoring an envelope"),
                    }
                }
            }
        }
        self.store(&mut unstored).await;
    }

    /// Stores the edits heard but not stored yet, those of each scene merged into one.
    /// A scene found gone is left and refused.
    async fn store(&mut self, unstored: &mut Unstored) {
        for (scene, updates) in unstored.0.drain() {
            let Some(joined) = self.joined.get(&scene) else {
                continue;
            };
            let merged = match updates.len() {
                1 => Ok(updates.concat()),
                _ => yrs::merge_updates_v1(&updates),
            };
            let stored = match merged {
                Ok(update) => joined.present.persist(&update).await,
                Err(problem) => {
                    warn!(%scene, %problem, "edits could not be merged, so they are stored one by one");
                    let mut stored = Ok(());
                    for update in &updates {
                        stored = joined.present.persist(update).await;
                        if stored.is_err() {
                            break;
                        }
                    }
                    stored
                }
            };
            match stored {
                Ok(()) => {}
                Err(ScenesError::Store(StoreError::NotFound(_))) => {
                    self.joined.remove(&scene);
                    let _ = self.to_client.send(Envelope::Refused(scene).encode());
                }
                Err(problem) => {
                    warn!(%scene, %problem, "an edit reached the scene but not the store");
                }
            }
        }
    }

    async fn join(&mut self, scene: String) {
        if self.joined.contains_key(&scene) {
            return;
        }
        if self.joined.len() >= MOST_JOINED {
            let _ = self.to_client.send(Envelope::Refused(scene).encode());
            return;
        }

        let present = match scene.parse::<SceneId>() {
            Ok(id) => self.live.join(id).await.ok(),
            Err(_) => None,
        };
        let admitted = match present {
            Some(present) => match (present.watch_access(), present.access(&self.agent).await) {
                (_, Ok(Access::Stranger)) => None,
                (watch, Ok(access)) => Some((present, access, watch)),
                (_, Err(problem)) => {
                    warn!(%scene, %problem, "who may join a scene could not be asked");
                    None
                }
            },
            None => None,
        };
        let Some((present, access, watch)) = admitted else {
            let _ = self.to_client.send(Envelope::Refused(scene).encode());
            return;
        };

        let wrapping = {
            let scene = scene.clone();

            Arc::new(move |frame| {
                Envelope::Carry {
                    scene: scene.clone(),
                    frame,
                }
                .encode()
            })
        };
        let peer = Peer::arrive(
            self.live.next_peer(),
            self.to_client.clone(),
            wrapping,
            present.scene(),
        );
        peer.deliver(&present.greet(), &present);
        self.joined.insert(
            scene,
            Joined {
                peer,
                present,
                access,
                watch,
            },
        );
    }

    pub async fn access_changed(&mut self) -> String {
        if self.joined.is_empty() {
            return future::pending().await;
        }
        let watching = self.joined.iter_mut().map(|(scene, joined)| {
            Box::pin(async move {
                joined.watch.changed().await;
                scene.clone()
            })
        });

        select_all(watching).await.0
    }

    pub async fn ask_again(&mut self, scene: String) {
        let Some(joined) = self.joined.get_mut(&scene) else {
            return;
        };

        match joined.present.access(&self.agent).await {
            Ok(Access::Stranger) => {}
            Ok(access) => {
                joined.access = access;
                return;
            }
            Err(problem) => warn!(%scene, %problem, "who may stay in a scene could not be asked"),
        }
        self.joined.remove(&scene);
        let _ = self.to_client.send(Envelope::Refused(scene).encode());
    }

    async fn carry(&mut self, scene: &str, frame: &[u8], unstored: &mut Unstored) {
        let Some(Joined {
            peer,
            present,
            access,
            ..
        }) = self.joined.get(scene)
        else {
            warn!(%scene, "ignoring a frame for a scene this connection has not joined");
            return;
        };
        let message = match Message::decode(frame) {
            Ok(message) => message,
            Err(problem) => {
                warn!(peer = peer.id(), %problem, "ignoring a frame");
                return;
            }
        };
        if *access == Access::Reader && message.changes_the_text() {
            return;
        }
        let message = match message {
            Message::Awareness(update) => {
                let account = match &self.agent {
                    Agent::Account(account) => Some(account.as_str()),
                    _ => None,
                };
                match present
                    .scene()
                    .admitted_awareness(peer.id(), account, &update)
                {
                    Some(kept) => Message::Awareness(kept),
                    None => return,
                }
            }
            message => message,
        };
        if matches!(message, Message::WhatDoYouHave(_)) {
            self.store(unstored).await;
        }
        let Some(Joined { peer, present, .. }) = self.joined.get(scene) else {
            return;
        };

        match present.receive(message) {
            Ok(reaction) => {
                peer.deliver(&reaction, present);
                if let Some(update) = reaction.to_store {
                    unstored.0.entry(scene.to_owned()).or_default().push(update);
                }
            }
            Err(LiveSceneError::TooLarge) => {
                warn!(peer = peer.id(), %scene, "refusing a scene that an edit would make too large");
                self.joined.remove(scene);
                let _ = self
                    .to_client
                    .send(Envelope::Refused(scene.to_owned()).encode());
            }
            Err(problem) => warn!(peer = peer.id(), %problem, "ignoring a frame"),
        }
    }
}

/// Edits that reached their scene but not yet the store, by scene, in the order they were heard.
#[derive(Default)]
struct Unstored(HashMap<String, Vec<Vec<u8>>>);
