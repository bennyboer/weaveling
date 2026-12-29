use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::ops::Deref;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard, Weak};
use std::time::Duration;

use async_trait::async_trait;
use authorizing::AccessWatch;
use eventsourcing::Agent;
use messaging::{Broadcasting, Unheard};
use quotation::QuotationMarks;
use runtime::{AbortHandle, Instant as Moment};
use scenes_core::{
    Access, Block, Scene, SceneError, SceneId, SceneRestyler, ScenesCore, ScenesError, StoreError,
};
use thiserror::Error;
use tokio::sync::{Mutex as OneAtATime, broadcast};
use tracing::warn;
use web_time::Instant;

use crate::awareness::Speakers;
use crate::protocol::Message;
use crate::relaying::{Relay, Relayed};

pub type PeerId = usize;

/// Who passes on what another instance relayed. No peer has this id, as they are counted from one.
const RELAYED: PeerId = 0;

/// An update that holds no edit, which an instance holding nothing more has no need to relay.
const NOTHING_MISSED: [u8; 2] = [0, 0];

type Rooms = HashMap<SceneId, Room>;

pub(crate) const BACKLOG: usize = 256;
const GRACE: Duration = Duration::from_secs(30);
const SWEEP_EVERY: Duration = Duration::from_secs(10);
const TELL_AT_MOST_EVERY: Duration = Duration::from_secs(2);

/// The most a scene holds, in bytes, as its whole text with every edit is sent.
/// That is many times a novel's chapter, so only someone filling the server would write more.
pub const LARGEST_SCENE: usize = 5 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum LiveSceneError {
    #[error(transparent)]
    Scene(#[from] SceneError),
    #[error("a scene holds at most {LARGEST_SCENE} bytes")]
    TooLarge,
}

#[derive(Debug, Clone)]
pub struct Overheard {
    pub from: PeerId,
    pub frame: Vec<u8>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reaction {
    pub to_sender: Option<Message>,
    pub to_others: Option<Message>,
    pub to_store: Option<Vec<u8>>,
}

/// What a live scene holds, in bytes, as far as it has been counted.
/// Each edit adds its own length, which is at least what it makes the scene grow by, so the count
/// is never below what the scene holds. It is measured again only once it comes near the limit.
struct Held {
    bytes: usize,
    measured: bool,
}

pub struct LiveScene {
    scene: Scene,
    held: Mutex<Held>,
    traffic: broadcast::Sender<Overheard>,
    unsaved: AtomicBool,
    gone: AtomicBool,
    untold: AtomicBool,
    retell_waiting: AtomicBool,
    telling: OneAtATime<()>,
    told_at: Mutex<Option<Moment>>,
    opening_told: Mutex<Option<String>>,
    assets_told: Mutex<Option<BTreeSet<String>>>,
    text_told: Mutex<Option<Vec<Block>>>,
    speakers: Speakers,
    relay: Option<Arc<Relay>>,
}

impl LiveScene {
    pub(crate) fn opened(scene: Scene, relay: Option<Arc<Relay>>) -> Self {
        LiveScene {
            held: Mutex::new(Held {
                bytes: scene.everything().len(),
                measured: true,
            }),
            scene,
            traffic: broadcast::channel(BACKLOG).0,
            unsaved: AtomicBool::new(false),
            gone: AtomicBool::new(false),
            untold: AtomicBool::new(false),
            retell_waiting: AtomicBool::new(false),
            telling: OneAtATime::new(()),
            told_at: Mutex::new(None),
            opening_told: Mutex::new(None),
            assets_told: Mutex::new(None),
            text_told: Mutex::new(None),
            speakers: Speakers::default(),
            relay,
        }
    }

    /// Keeps of an awareness update only what the peer may say: its own account, for the clients it brought in.
    /// Returns the update to pass on, or nothing when none of it may be passed on.
    pub fn admitted_awareness(
        &self,
        peer: PeerId,
        account: Option<&str>,
        update: &[u8],
    ) -> Option<Vec<u8>> {
        self.speakers.admitted(peer, account, update)
    }

    /// Tells the others at once that the clients a leaving peer spoke for are gone.
    pub fn farewell(&self, peer: PeerId) {
        if let Some(gone) = self.speakers.farewell(peer) {
            self.broadcast(Overheard {
                from: peer,
                frame: Message::Awareness(gone).encode(),
            });
        }
    }

    fn next_telling_in(&self) -> Duration {
        self.told_at
            .lock()
            .expect("live scene telling lock poisoned")
            .map_or(Duration::ZERO, |counted| {
                TELL_AT_MOST_EVERY.saturating_sub(counted.elapsed())
            })
    }

    async fn retell(&self, scenes: &ScenesCore) {
        let _telling = self.telling.lock().await;
        if !self.untold.swap(false, Ordering::AcqRel) {
            return;
        }
        *self
            .told_at
            .lock()
            .expect("live scene telling lock poisoned") = Some(Moment::now());

        match self.tell_what_it_holds(scenes).await {
            Ok(()) | Err(ScenesError::Store(StoreError::NotFound(_))) => {}
            Err(problem) => {
                self.untold.store(true, Ordering::Release);
                warn!(scene = %self.id(), %problem, "what a scene holds could not be told");
            }
        }
    }

    async fn tell_what_it_holds(&self, scenes: &ScenesCore) -> Result<(), ScenesError> {
        let id = self.id().to_string();
        let as_of = scenes.prose_version_of(&id).await?;
        let opening = self.scene.opening();
        let changed = self
            .opening_told
            .lock()
            .expect("live scene opening lock poisoned")
            .as_ref()
            != Some(&opening);
        let assets = self.scene.assets();
        let assets_changed = self
            .assets_told
            .lock()
            .expect("live scene assets lock poisoned")
            .as_ref()
            != Some(&assets);
        let blocks = self.scene.blocks();
        let text_changed = self
            .text_told
            .lock()
            .expect("live scene text lock poisoned")
            .as_ref()
            != Some(&blocks);

        scenes
            .announce_what_it_holds(
                &id,
                self.scene.words(),
                changed.then_some(opening.as_str()),
                assets_changed.then_some(&assets),
                text_changed.then_some(blocks.as_slice()),
                as_of,
            )
            .await?;
        *self
            .opening_told
            .lock()
            .expect("live scene opening lock poisoned") = Some(opening);
        *self
            .assets_told
            .lock()
            .expect("live scene assets lock poisoned") = Some(assets);
        *self
            .text_told
            .lock()
            .expect("live scene text lock poisoned") = Some(blocks);

        Ok(())
    }

    async fn store_unsaved(&self, scenes: &ScenesCore) -> Result<(), ScenesError> {
        if !self.unsaved.swap(false, Ordering::AcqRel) {
            return Ok(());
        }

        let stored = scenes
            .apply(&self.id().to_string(), &self.scene.everything())
            .await;
        if let Err(problem) = &stored
            && !matches!(problem, ScenesError::Store(StoreError::NotFound(_)))
        {
            self.unsaved.store(true, Ordering::Release);
        }

        stored
    }

    pub fn id(&self) -> SceneId {
        self.scene.id()
    }

    pub fn text(&self) -> String {
        self.scene.text()
    }

    pub fn everything(&self) -> Vec<u8> {
        self.scene.everything()
    }

    pub fn restyled(&self, style: QuotationMarks, change: u64) -> Option<Vec<u8>> {
        self.scene.restyled(style, change)
    }

    pub fn listen(&self) -> broadcast::Receiver<Overheard> {
        self.traffic.subscribe()
    }

    /// Tells the peers in the scene what happened, and relays it to the same scene on the other instances.
    pub fn broadcast(&self, overheard: Overheard) {
        if let Some(relay) = &self.relay {
            relay.pass_on(self.id(), overheard.frame.clone());
        }
        self.tell_the_peers(overheard);
    }

    fn tell_the_peers(&self, overheard: Overheard) {
        let _ = self.traffic.send(overheard);
    }

    /// Asks the other instances for what they hold of the scene and this instance does not.
    /// So what was written there but not yet stored reaches a scene just read from the store.
    fn ask_the_others(&self) {
        if let Some(relay) = &self.relay {
            relay.pass_on(
                self.id(),
                Message::WhatDoYouHave(self.scene.state_vector()).encode(),
            );
        }
    }

    /// Takes in what another instance relayed for the scene, and passes it on to the peers here.
    /// An edit heard twice changes nothing the second time.
    fn hear_relayed(&self, message: Message) -> Result<(), LiveSceneError> {
        let frame = match message {
            Message::WhatDoYouHave(state_vector) => {
                let missed = self.scene.changes_since(&state_vector)?;
                if let Some(relay) = &self.relay
                    && missed != NOTHING_MISSED
                {
                    relay.pass_on(self.id(), Message::HereIsWhatYouMissed(missed).encode());
                }
                return Ok(());
            }
            Message::HereIsWhatYouMissed(update) | Message::JustHappened(update) => {
                self.apply(&update)?;
                Message::JustHappened(update).encode()
            }
            message @ (Message::Awareness(_) | Message::WhoIsHere) => message.encode(),
        };
        self.tell_the_peers(Overheard {
            from: RELAYED,
            frame,
        });

        Ok(())
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held
            .lock()
            .expect("what a scene holds is never poisoned")
    }

    /// Applies an edit a client sent, unless the scene would then hold more than it may.
    /// An edit that only deletes what the scene holds is always taken, so a full scene can shrink.
    /// The scene is measured again only when its count comes near the limit and something changed
    /// since it was last measured.
    fn take(&self, update: &[u8]) -> Result<(), LiveSceneError> {
        let mut held = self.held();
        if held.bytes.saturating_add(update.len()) > LARGEST_SCENE
            && !self.scene.only_deletes_from(update)
        {
            if !held.measured {
                held.bytes = self.scene.everything().len();
                held.measured = true;
            }
            if held.bytes.saturating_add(update.len()) > LARGEST_SCENE {
                return Err(LiveSceneError::TooLarge);
            }
        }
        self.scene.apply(update)?;
        held.bytes = held.bytes.saturating_add(update.len());
        held.measured = false;

        Ok(())
    }

    fn apply(&self, update: &[u8]) -> Result<(), LiveSceneError> {
        let mut held = self.held();
        self.scene.apply(update)?;
        held.bytes = held.bytes.saturating_add(update.len());
        held.measured = false;

        Ok(())
    }

    pub fn greet(&self) -> Reaction {
        Reaction {
            to_sender: Some(Message::WhatDoYouHave(self.scene.state_vector())),
            to_others: Some(Message::WhoIsHere),
            ..Reaction::default()
        }
    }

    pub fn receive(&self, message: Message) -> Result<Reaction, LiveSceneError> {
        match message {
            Message::WhatDoYouHave(state_vector) => Ok(Reaction {
                to_sender: Some(Message::HereIsWhatYouMissed(
                    self.scene.changes_since(&state_vector)?,
                )),
                ..Reaction::default()
            }),
            Message::HereIsWhatYouMissed(update) | Message::JustHappened(update) => {
                self.take(&update)?;

                Ok(Reaction {
                    to_others: Some(Message::JustHappened(update.clone())),
                    to_store: Some(update),
                    ..Reaction::default()
                })
            }
            Message::Awareness(payload) => Ok(Reaction {
                to_others: Some(Message::Awareness(payload)),
                ..Reaction::default()
            }),
            Message::WhoIsHere => Ok(Reaction {
                to_others: Some(Message::WhoIsHere),
                ..Reaction::default()
            }),
        }
    }
}

pub struct Presence {
    scene: Arc<LiveScene>,
    shared: Arc<Shared>,
}

impl Presence {
    pub fn scene(&self) -> &Arc<LiveScene> {
        &self.scene
    }

    pub async fn access(&self, agent: &Agent) -> Result<Access, ScenesError> {
        self.shared.scenes.access(&self.scene.scene, agent).await
    }

    pub fn watch_access(&self) -> AccessWatch {
        self.shared
            .scenes
            .watch_access(self.scene.scene.project().as_str())
    }

    pub async fn persist(&self, update: &[u8]) -> Result<(), ScenesError> {
        let whole = self
            .scene
            .unsaved
            .swap(false, Ordering::AcqRel)
            .then(|| self.scene.scene.everything());
        let persisted = self
            .shared
            .scenes
            .apply(
                &self.scene.id().to_string(),
                whole.as_deref().unwrap_or(update),
            )
            .await;
        match persisted {
            Ok(()) => self.tell_soon().await,
            Err(ScenesError::Store(StoreError::NotFound(_))) => {
                self.scene.gone.store(true, Ordering::Release)
            }
            Err(_) => self.scene.unsaved.store(true, Ordering::Release),
        }

        persisted
    }

    async fn tell_soon(&self) {
        self.scene.untold.store(true, Ordering::Release);
        let wait = self.scene.next_telling_in();

        if wait.is_zero() {
            self.scene.retell(&self.shared.scenes).await;
            return;
        }
        if self.scene.retell_waiting.swap(true, Ordering::AcqRel) {
            return;
        }

        let scene = self.scene.clone();
        let scenes = self.shared.scenes.clone();
        runtime::spawn(async move {
            runtime::sleep(wait).await;
            scene.retell_waiting.store(false, Ordering::Release);
            scene.retell(&scenes).await;
        });
    }
}

impl Deref for Presence {
    type Target = LiveScene;

    fn deref(&self) -> &LiveScene {
        &self.scene
    }
}

impl Drop for Presence {
    fn drop(&mut self) {
        let mut rooms = self.shared.write();

        if let Some(room) = rooms.get_mut(&self.scene.id())
            && Arc::ptr_eq(&room.scene, &self.scene)
        {
            room.present -= 1;
            if room.present == 0 {
                room.idle_since = Some(Instant::now());
            }
        }
    }
}

struct Room {
    scene: Arc<LiveScene>,
    present: usize,
    idle_since: Option<Instant>,
}

impl Room {
    fn left_before(&self, idle_before: Instant) -> bool {
        self.present == 0 && self.idle_since.is_some_and(|since| since <= idle_before)
    }
}

struct Shared {
    rooms: RwLock<Rooms>,
    peers: AtomicUsize,
    rooms_let_go: AtomicUsize,
    scenes: ScenesCore,
    sweeping: AtomicBool,
    relay: Option<Arc<Relay>>,
    hearing: Option<AbortHandle>,
}

impl Drop for Shared {
    fn drop(&mut self) {
        if let Some(hearing) = &self.hearing {
            hearing.abort();
        }
    }
}

impl Shared {
    fn read(&self) -> RwLockReadGuard<'_, Rooms> {
        self.rooms.read().expect("live scenes lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Rooms> {
        self.rooms.write().expect("live scenes lock poisoned")
    }
}

#[derive(Clone)]
pub struct LiveScenes {
    shared: Arc<Shared>,
}

impl LiveScenes {
    /// Live scenes whose peers are those of this instance alone.
    pub fn new(scenes: ScenesCore) -> Self {
        LiveScenes {
            shared: Arc::new(crate::live_scenes::shared(scenes, None, None)),
        }
    }

    /// Live scenes that relay what happens in them over `broadcasting`,
    /// and take in what the same scenes on the other instances relay.
    /// So writers of one scene see each other type, whichever instance each is on.
    /// They hear from when this returns.
    pub async fn relaying_over(
        scenes: ScenesCore,
        broadcasting: Arc<dyn Broadcasting>,
    ) -> Result<Self, Unheard> {
        let (relay, mut heard) = Relay::over(broadcasting).await?;
        let shared = Arc::new_cyclic(|shared: &Weak<Shared>| {
            let shared = shared.clone();
            let hearing = runtime::spawn(async move {
                while let Some(relayed) = heard.next().await {
                    let Some(shared) = shared.upgrade() else {
                        return;
                    };
                    LiveScenes { shared }.hear_relayed(&relayed);
                }
            })
            .abort_handle();

            crate::live_scenes::shared(scenes, Some(Arc::new(relay)), Some(hearing))
        });

        Ok(LiveScenes { shared })
    }

    fn hear_relayed(&self, relayed: &[u8]) {
        let relayed = match Relayed::decode(relayed) {
            Ok(relayed) => relayed,
            Err(problem) => {
                warn!(%problem, "what was heard is no relayed frame, so it is let by");
                return;
            }
        };
        if self
            .shared
            .relay
            .as_ref()
            .is_none_or(|relay| relay.is_own(&relayed))
        {
            return;
        }
        let Ok(id) = relayed.scene.parse::<SceneId>() else {
            warn!(scene = %relayed.scene, "a frame was relayed for no scene, so it is let by");
            return;
        };
        let Some(scene) = self.shared.read().get(&id).map(|room| room.scene.clone()) else {
            return;
        };

        let heard = Message::decode(&relayed.frame)
            .map_err(|problem| problem.to_string())
            .and_then(|message| {
                scene
                    .hear_relayed(message)
                    .map_err(|problem| problem.to_string())
            });
        if let Err(problem) = heard {
            warn!(scene = %id, %problem, "a relayed frame is let by");
        }
    }

    /// Joins the scene's room, opening it from the store if it is not live.
    /// A room whose scene was found gone, as when it went into the trash, is let go and the scene read anew,
    /// so a scene restored meanwhile comes back as it stands, and one still gone is not found.
    pub async fn join(&self, id: SceneId) -> Result<Presence, ScenesError> {
        self.start_sweeping();

        loop {
            if let Some(entered) = self.enter(id, None) {
                if !entered.scene.gone.load(Ordering::Acquire) {
                    return Ok(entered);
                }
                self.let_go_of_gone(&entered.scene);
            }

            let let_go = self.shared.rooms_let_go.load(Ordering::Acquire);
            let scene = self.shared.scenes.open(&id.to_string()).await?;
            if let Some(entered) = self.enter(id, Some((scene, let_go))) {
                return Ok(entered);
            }
        }
    }

    pub fn next_peer(&self) -> PeerId {
        self.shared.peers.fetch_add(1, Ordering::Relaxed)
    }

    pub fn is_live(&self, id: SceneId) -> bool {
        self.shared.read().contains_key(&id)
    }

    pub async fn sweep(&self, idle_before: Instant) {
        let idle: Vec<Arc<LiveScene>> = self
            .shared
            .read()
            .values()
            .filter(|room| room.left_before(idle_before))
            .map(|room| room.scene.clone())
            .collect();

        for scene in idle {
            if self.flushed(&scene).await {
                scene.retell(&self.shared.scenes).await;
                self.let_go(&scene, idle_before);
            }
        }
    }

    async fn flushed(&self, scene: &LiveScene) -> bool {
        match scene.store_unsaved(&self.shared.scenes).await {
            Ok(()) | Err(ScenesError::Store(StoreError::NotFound(_))) => true,
            Err(problem) => {
                warn!(scene = %scene.id(), %problem, "a scene could not be flushed, so it stays live");
                false
            }
        }
    }

    pub async fn tell_the_untold(&self, at_most: usize) -> Result<u64, ScenesError> {
        let mut told = 0;

        for id in self.shared.scenes.untold(at_most).await? {
            let present = match self.join(id).await {
                Ok(present) => present,
                Err(ScenesError::Store(StoreError::NotFound(_))) => continue,
                Err(problem) => return Err(problem),
            };
            present.scene.untold.store(true, Ordering::Release);
            present.scene.retell(&self.shared.scenes).await;
            if !present.scene.untold.load(Ordering::Acquire) {
                told += 1;
            }
        }

        Ok(told)
    }

    pub async fn settle(&self) {
        let live: Vec<Arc<LiveScene>> = self
            .shared
            .read()
            .values()
            .map(|room| room.scene.clone())
            .collect();

        for scene in live {
            self.flushed(&scene).await;
            scene.retell(&self.shared.scenes).await;
        }
    }

    fn let_go(&self, scene: &Arc<LiveScene>, idle_before: Instant) {
        let mut rooms = self.shared.write();

        let still_idle = rooms.get(&scene.id()).is_some_and(|room| {
            Arc::ptr_eq(&room.scene, scene)
                && room.left_before(idle_before)
                && !scene.unsaved.load(Ordering::Acquire)
        });
        if still_idle {
            rooms.remove(&scene.id());
            self.shared.rooms_let_go.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Lets the room of a scene found gone go, so the next join reads the scene from the store.
    /// Whoever is still in it stays with the old room, which stores nothing more.
    fn let_go_of_gone(&self, scene: &Arc<LiveScene>) {
        let mut rooms = self.shared.write();

        if rooms
            .get(&scene.id())
            .is_some_and(|room| Arc::ptr_eq(&room.scene, scene))
        {
            rooms.remove(&scene.id());
            self.shared.rooms_let_go.fetch_add(1, Ordering::AcqRel);
        }
    }

    fn enter(&self, id: SceneId, hydrated: Option<(Scene, usize)>) -> Option<Presence> {
        let mut rooms = self.shared.write();
        let read_since_a_room_was_let_go = hydrated
            .as_ref()
            .is_some_and(|(_, let_go)| self.shared.rooms_let_go.load(Ordering::Acquire) != *let_go);

        let room = match (rooms.entry(id), hydrated) {
            (Entry::Occupied(found), _) => found.into_mut(),
            (Entry::Vacant(vacant), Some((scene, _))) => {
                if read_since_a_room_was_let_go {
                    return None;
                }

                let scene = LiveScene::opened(scene, self.shared.relay.clone());
                scene.ask_the_others();
                vacant.insert(Room {
                    scene: Arc::new(scene),
                    present: 0,
                    idle_since: None,
                })
            }
            (Entry::Vacant(_), None) => return None,
        };
        room.present += 1;

        Some(Presence {
            scene: room.scene.clone(),
            shared: self.shared.clone(),
        })
    }

    fn start_sweeping(&self) {
        if self.shared.sweeping.swap(true, Ordering::AcqRel) {
            return;
        }

        let shared = Arc::downgrade(&self.shared);
        runtime::spawn(async move {
            let mut ticks = runtime::interval(SWEEP_EVERY);
            loop {
                ticks.tick().await;
                let Some(shared) = shared.upgrade() else {
                    return;
                };
                let idle_before = Instant::now()
                    .checked_sub(GRACE)
                    .unwrap_or_else(Instant::now);
                LiveScenes { shared }.sweep(idle_before).await;
            }
        });
    }
}

fn shared(scenes: ScenesCore, relay: Option<Arc<Relay>>, hearing: Option<AbortHandle>) -> Shared {
    Shared {
        rooms: RwLock::new(Rooms::new()),
        peers: AtomicUsize::new(1),
        rooms_let_go: AtomicUsize::new(0),
        scenes,
        sweeping: AtomicBool::new(false),
        relay,
        hearing,
    }
}

#[async_trait]
impl SceneRestyler for LiveScenes {
    async fn restyle(
        &self,
        scene: SceneId,
        style: QuotationMarks,
        change: u64,
    ) -> Result<bool, ScenesError> {
        match self
            .shared
            .scenes
            .restyle_in_the_trash(scene, style, change)
            .await
        {
            Err(ScenesError::NotTrashed) => self.restyle_live(scene, style, change).await,
            restyled => restyled,
        }
    }
}

impl LiveScenes {
    /// Restyles a scene in its room, so whoever writes in it is told at once.
    async fn restyle_live(
        &self,
        scene: SceneId,
        style: QuotationMarks,
        change: u64,
    ) -> Result<bool, ScenesError> {
        let presence = self.join(scene).await?;
        let Some(update) = presence.restyled(style, change) else {
            presence.store_unsaved(&self.shared.scenes).await?;
            return Ok(false);
        };
        presence.broadcast(Overheard {
            from: self.next_peer(),
            frame: Message::JustHappened(update.clone()).encode(),
        });
        presence.persist(&update).await?;

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use scenes_core::ProjectLink;
    use time::{Duration, OffsetDateTime};
    use yrs::updates::decoder::Decode;
    use yrs::{
        Doc, ReadTxn, StateVector, Transact, Update, XmlElementPrelim, XmlFragment, XmlTextPrelim,
    };

    use super::*;

    fn an_id(seconds: i64) -> SceneId {
        SceneId::generate(OffsetDateTime::UNIX_EPOCH + Duration::seconds(seconds))
    }

    fn a_paragraph(saying: &str) -> Vec<u8> {
        let doc = Doc::new();
        let fragment = doc.get_or_insert_xml_fragment(scenes_core::FRAGMENT);
        {
            let mut txn = doc.transact_mut();
            let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
            paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
        }

        doc.transact()
            .encode_state_as_update_v1(&StateVector::default())
    }

    fn an_empty_scene(id: SceneId) -> Scene {
        Scene::empty(id, ProjectLink::from("project_1"))
    }

    fn a_live_scene() -> LiveScene {
        LiveScene::opened(an_empty_scene(an_id(1_000)), None)
    }

    fn deliver(scene: &LiveScene, message: Message) -> Reaction {
        scene
            .receive(message)
            .expect("the scene should accept this")
    }

    #[test]
    fn a_scene_takes_no_edit_that_would_make_it_hold_more_than_it_may() {
        // given: a live scene holding a long paragraph
        let scene = a_live_scene();
        deliver(
            &scene,
            Message::JustHappened(a_paragraph(&"a".repeat(LARGEST_SCENE - 1_000))),
        );

        // when: a paragraph pushing it past the limit arrives
        let refused = scene.receive(Message::JustHappened(a_paragraph(&"b".repeat(2_000))));

        // then: it is refused, and the scene keeps what it held
        assert!(
            matches!(refused, Err(LiveSceneError::TooLarge)),
            "{refused:?}"
        );
        assert!(!scene.text().contains('b'));
        // and: a short one still fits
        deliver(&scene, Message::JustHappened(a_paragraph("c")));
        assert!(scene.text().contains('c'));
    }

    fn its_first_paragraph_deleted(scene: &LiveScene) -> Vec<u8> {
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(
                Update::decode_v1(&scene.scene.everything()).expect("the scene encodes itself"),
            )
            .expect("the scene's own state applies");
        let before = doc.transact().state_vector();
        let fragment = doc.get_or_insert_xml_fragment(scenes_core::FRAGMENT);
        fragment.remove_range(&mut doc.transact_mut(), 0, 1);

        doc.transact().encode_state_as_update_v1(&before)
    }

    #[test]
    fn a_full_scene_still_takes_an_edit_that_deletes_and_then_has_room_again() {
        // given: a live scene too full for another long paragraph
        let scene = a_live_scene();
        deliver(
            &scene,
            Message::JustHappened(a_paragraph(&"a".repeat(LARGEST_SCENE - 1_000))),
        );
        let deleting = its_first_paragraph_deleted(&scene);
        assert!(
            scene
                .receive(Message::JustHappened(a_paragraph(&"b".repeat(2_000))))
                .is_err()
        );

        // when: its long paragraph is deleted
        deliver(&scene, Message::JustHappened(deleting));

        // then: the long paragraph is gone
        assert!(!scene.text().contains('a'));
        // and: the paragraph refused before now fits
        deliver(
            &scene,
            Message::JustHappened(a_paragraph(&"b".repeat(2_000))),
        );
        assert!(scene.text().contains('b'));
    }

    #[test]
    fn a_greeting_publishes_what_the_scene_already_has() {
        // given: a live scene with prose
        let scene = a_live_scene();
        deliver(
            &scene,
            Message::JustHappened(a_paragraph("The loom stood silent.")),
        );

        // when: a newcomer is greeted
        let Some(Message::WhatDoYouHave(state_vector)) = scene.greet().to_sender else {
            panic!("a greeting should ask the newcomer for their state");
        };

        // then: the greeting carries what the scene has
        assert!(
            !state_vector.is_empty(),
            "the scene should publish its own state"
        );
    }

    #[test]
    fn a_greeting_also_asks_the_others_to_republish_their_cursors() {
        // given: a live scene
        let scene = a_live_scene();

        // when: a newcomer is greeted
        let reaction = scene.greet();

        // then: the others are asked who is here
        assert_eq!(
            reaction.to_others,
            Some(Message::WhoIsHere),
            "without this a newcomer sees no cursors until someone moves"
        );
        // and: nothing is stored
        assert_eq!(reaction.to_store, None, "joining is not a write");
    }

    #[test]
    fn a_newcomer_asking_what_we_have_is_told_everything() {
        // given: a live scene with prose
        let scene = a_live_scene();
        deliver(
            &scene,
            Message::JustHappened(a_paragraph("The loom stood silent.")),
        );
        // and: a newcomer holding nothing
        let newcomer = an_empty_scene(an_id(2_000));

        // when: the newcomer asks what the scene has
        let reaction = deliver(&scene, Message::WhatDoYouHave(newcomer.state_vector()));

        // then: what it is told brings it up to date
        let Some(Message::HereIsWhatYouMissed(catch_up)) = reaction.to_sender else {
            panic!("expected a catch-up update, got {:?}", reaction.to_sender);
        };
        newcomer.apply(&catch_up).expect("catch-up should apply");
        assert_eq!(newcomer.text(), "The loom stood silent.");
    }

    #[test]
    fn catching_a_newcomer_up_tells_nobody_else_and_stores_nothing() {
        // given: a live scene
        let scene = a_live_scene();

        // when: a newcomer asks what it has
        let reaction = deliver(
            &scene,
            Message::WhatDoYouHave(an_empty_scene(an_id(2)).state_vector()),
        );

        // then: nobody else is told
        assert_eq!(reaction.to_others, None);
        // and: nothing is stored
        assert_eq!(reaction.to_store, None, "a read must not write");
    }

    #[test]
    fn an_edit_reaches_the_other_peers_and_the_store_but_is_not_echoed_back() {
        // given: a live scene
        let scene = a_live_scene();
        let update = a_paragraph("The loom stood silent.");

        // when: a peer's edit arrives
        let reaction = deliver(&scene, Message::JustHappened(update.clone()));

        // then: it is not sent back to that peer
        assert_eq!(
            reaction.to_sender, None,
            "a peer must not receive its own edit"
        );
        // and: it reaches the others
        assert_eq!(
            reaction.to_others,
            Some(Message::JustHappened(update.clone()))
        );
        // and: the store, as it was
        assert_eq!(
            reaction.to_store,
            Some(update),
            "an edit must be handed to the store verbatim"
        );
    }

    #[test]
    fn a_live_scene_holds_the_document_itself_not_just_a_pipe() {
        // given: a live scene
        let scene = a_live_scene();

        // when: an edit arrives
        deliver(
            &scene,
            Message::JustHappened(a_paragraph("The loom stood silent.")),
        );

        // then: the scene holds its prose
        assert_eq!(
            scene.text(),
            "The loom stood silent.",
            "the room must be able to serve a peer who was never connected"
        );
    }

    #[test]
    fn a_catch_up_from_a_peer_is_absorbed_like_any_other_edit() {
        // given: a live scene
        let scene = a_live_scene();

        // when: a catch-up from a peer arrives
        let reaction = deliver(
            &scene,
            Message::HereIsWhatYouMissed(a_paragraph("The loom stood silent.")),
        );

        // then: the scene holds its prose
        assert_eq!(scene.text(), "The loom stood silent.");
        // and: it is stored
        assert!(reaction.to_store.is_some(), "it is still durable prose");
    }

    #[test]
    fn awareness_is_relayed_without_being_understood_or_stored() {
        // given: a live scene
        let scene = a_live_scene();
        let nonsense = vec![200, 13, 42, 7];

        // when: awareness it cannot read arrives
        let reaction = deliver(&scene, Message::Awareness(nonsense.clone()));

        // then: it reaches the others as it came
        assert_eq!(reaction.to_others, Some(Message::Awareness(nonsense)));
        // and: not the sender
        assert_eq!(reaction.to_sender, None);
        // and: not the store
        assert_eq!(
            reaction.to_store, None,
            "presence must never reach the store"
        );
        // and: the document is untouched
        assert_eq!(scene.text(), "", "awareness must not touch the document");
    }

    #[test]
    fn asking_who_is_here_reaches_the_other_peers() {
        // given: a live scene
        let scene = a_live_scene();

        // when: a peer asks who is here
        let reaction = deliver(&scene, Message::WhoIsHere);

        // then: the others are asked
        assert_eq!(reaction.to_others, Some(Message::WhoIsHere));
        // and: nothing is stored
        assert_eq!(reaction.to_store, None);
    }

    #[test]
    fn an_unusable_update_is_refused_and_changes_nothing() {
        // given: a live scene with prose
        let scene = a_live_scene();
        deliver(
            &scene,
            Message::JustHappened(a_paragraph("The loom stood silent.")),
        );

        // when: an unusable update arrives
        let outcome = scene.receive(Message::JustHappened(vec![255, 255, 255, 255]));

        // then: it is refused
        assert!(outcome.is_err(), "garbage must not be accepted");
        // and: the scene is as it was
        assert_eq!(
            scene.text(),
            "The loom stood silent.",
            "a refused update must leave the scene as it was"
        );
    }

    #[test]
    fn a_corrupt_state_vector_is_refused() {
        // given: a live scene
        let scene = a_live_scene();

        // then: a corrupt state vector is refused
        assert!(
            scene
                .receive(Message::WhatDoYouHave(vec![255, 255, 255, 255]))
                .is_err()
        );
    }
}
