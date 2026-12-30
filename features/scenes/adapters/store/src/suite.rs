#![cfg_attr(
    not(any(feature = "postgres", feature = "sqlite")),
    allow(dead_code, unused_imports, unused_macros)
)]

use std::collections::BTreeSet;
use std::ops::Deref;

use eventsourcing::AccountId;
use messaging::{Message, RoutingKey};
use scenes_core::{
    Block, FRAGMENT, IdeaLink, ProjectLink, Scene, SceneChange, SceneId, SceneStore, SceneTitle,
    StoreError,
};
use serde_json::{Value, json};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};
use yrs::{Doc, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment, XmlTextPrelim};

mod counts_and_versions;
mod idea_links;
mod listing;
mod storing;
mod tables;
mod telling;
mod titles;
mod trashing;

pub use counts_and_versions::*;
pub use idea_links::*;
pub use listing::*;
pub use storing::*;
pub use tables::*;
pub use telling::*;
pub use titles::*;
pub use trashing::*;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: SceneStore;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        self.committing_to(self.store())
    }

    fn committing_to<'a>(&'a self, store: &'a Self::Store) -> Committing<'a, Self::Store> {
        Committing {
            store,
            transactions: self.transactions(),
        }
    }

    async fn enqueued(&self) -> Vec<Message>;

    /// The routing keys of the published messages the outbox still keeps, in the order they were written.
    async fn kept_published(&self) -> Vec<String>;

    async fn cleanup(self);
}

#[async_trait::async_trait]
pub trait Tables: Workbench {
    fn on_the_same_tables(&self, compacting_after: i64) -> Self::Store;

    async fn compact(&self, id: SceneId) -> Result<bool, StoreError>;

    async fn rows(&self) -> Vec<bool>;

    async fn count(&self, query: &'static str) -> i64;
}

pub struct Committing<'a, S> {
    store: &'a S,
    transactions: &'a dyn Transactions,
}

impl<S: SceneStore> Committing<'_, S> {
    pub async fn begun(&self) -> Result<Transaction, StoreError> {
        self.transactions.begin().await.map_err(StoreError::backend)
    }

    pub fn uncommitted(&self) -> &S {
        self.store
    }

    pub async fn create(&self, scene: &Scene) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.create(&mut transaction, scene).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn apply(&self, id: SceneId, update: &[u8]) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.apply(&mut transaction, id, update).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn retitle(&self, id: SceneId, title: &SceneTitle) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.retitle(&mut transaction, id, title).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn announce_word_count(&self, id: SceneId, words: usize) -> Result<(), StoreError> {
        let as_of = self.store.prose_version_of(id).await?;
        self.announce_word_count_as_of(id, words, as_of).await
    }

    pub async fn announce_word_count_as_of(
        &self,
        id: SceneId,
        words: usize,
        as_of: u64,
    ) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store
            .announce_word_count(&mut transaction, id, words, as_of)
            .await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn announce_opening(
        &self,
        id: SceneId,
        opening: &str,
        as_of: u64,
    ) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store
            .announce_opening(&mut transaction, id, opening, as_of)
            .await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn announce_assets(
        &self,
        id: SceneId,
        assets: &BTreeSet<String>,
        as_of: u64,
    ) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store
            .announce_assets(&mut transaction, id, assets, as_of)
            .await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn announce_text(
        &self,
        id: SceneId,
        blocks: &[Block],
        as_of: u64,
    ) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store
            .announce_text(&mut transaction, id, blocks, as_of)
            .await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn link(&self, id: SceneId, idea: &IdeaLink) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.link(&mut transaction, id, idea).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn unlink(&self, id: SceneId, idea: &IdeaLink) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.unlink(&mut transaction, id, idea).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn unlink_everywhere(&self, idea: &IdeaLink) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.unlink_everywhere(&mut transaction, idea).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn delete(&self, id: SceneId) -> Result<(), StoreError> {
        let mut transaction = self.begun().await?;
        self.store.delete(&mut transaction, id).await?;
        transaction.finish().await.map_err(StoreError::backend)
    }

    pub async fn trash(
        &self,
        id: SceneId,
        until: OffsetDateTime,
    ) -> Result<OffsetDateTime, StoreError> {
        let mut transaction = self.begun().await?;
        let kept = self
            .store
            .trash(&mut transaction, id, until, Some(&a_deleter()))
            .await?;
        transaction.finish().await.map_err(StoreError::backend)?;

        Ok(kept)
    }

    pub async fn restore(&self, id: SceneId) -> Result<bool, StoreError> {
        let mut transaction = self.begun().await?;
        let restored = self.store.restore(&mut transaction, id).await?;
        transaction.finish().await.map_err(StoreError::backend)?;

        Ok(restored)
    }
}

impl<S> Deref for Committing<'_, S> {
    type Target = S;

    fn deref(&self) -> &S {
        self.store
    }
}

pub fn message_for(change: &SceneChange, at: OffsetDateTime) -> Message {
    let (routing, payload) = match change {
        SceneChange::IdeaLinked {
            scene,
            project,
            idea,
            version,
        } => (
            "scene.idea-linked",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "idea": idea.to_string(),
                "version": version,
            }),
        ),
        SceneChange::IdeaUnlinked {
            scene,
            project,
            idea,
            version,
        } => (
            "scene.idea-unlinked",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "idea": idea.to_string(),
                "version": version,
            }),
        ),
        SceneChange::Deleted { scene, project } => (
            "scene.deleted",
            json!({ "scene": scene.to_string(), "project": project.to_string() }),
        ),
        SceneChange::Trashed {
            scene,
            project,
            title,
            until,
            deleted_by,
            version,
        } => (
            "scene.trashed",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "title": title.to_string(),
                "until": until.unix_timestamp(),
                "deleted_by": deleted_by.as_ref().map(ToString::to_string),
                "version": version
            }),
        ),
        SceneChange::Restored {
            scene,
            project,
            version,
        } => (
            "scene.restored",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "version": version
            }),
        ),
        SceneChange::Created { scene, project } => (
            "scene.created",
            json!({ "scene": scene.to_string(), "project": project.to_string() }),
        ),
        SceneChange::Retitled {
            scene,
            project,
            title,
            version,
        } => (
            "scene.retitled",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "title": title.to_string(),
                "version": version
            }),
        ),
        SceneChange::OpeningChanged {
            scene,
            project,
            opening,
            version,
        } => (
            "scene.opening-changed",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "opening": opening,
                "version": version
            }),
        ),
        SceneChange::WordsCounted {
            scene,
            project,
            words,
            version,
        } => (
            "scene.words-counted",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "words": words,
                "version": version
            }),
        ),
        SceneChange::AssetsChanged {
            scene,
            project,
            assets,
            version,
        } => (
            "scene.assets-changed",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "assets": assets,
                "version": version
            }),
        ),
        SceneChange::TextSettled {
            scene,
            project,
            blocks,
            version,
        } => (
            "state.scene-text.changed",
            json!({
                "scene": scene.to_string(),
                "project": project.to_string(),
                "blocks": format!("{blocks:?}"),
                "version": version
            }),
        ),
    };

    Message::opening(
        RoutingKey::parse(routing).expect("a plain key is fine"),
        payload,
        at,
    )
}

pub fn told_after_creating(messages: Vec<Message>) -> Vec<(String, Value)> {
    told(messages)
        .into_iter()
        .filter(|(routing, _)| routing != "scene.created")
        .collect()
}

pub fn told(messages: Vec<Message>) -> Vec<(String, Value)> {
    messages
        .into_iter()
        .map(|message| (message.routing.to_string(), message.payload))
        .collect()
}

/// The account a test deletes scenes as.
pub fn a_deleter() -> AccountId {
    AccountId::from("account_deleter")
}

pub fn an_id(seconds: i64) -> SceneId {
    SceneId::generate(clock::at(seconds))
}

pub fn a_paragraph(saying: &str) -> Vec<u8> {
    let doc = Doc::new();
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    {
        let mut txn = doc.transact_mut();
        let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
        paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
    }

    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

pub fn a_project() -> ProjectLink {
    ProjectLink::from("project_1")
}

pub fn a_scene(id: SceneId, saying: &str) -> Scene {
    let scene = Scene::empty(id, a_project());
    scene
        .apply(&a_paragraph(saying))
        .expect("sample prose should apply");

    scene
}

pub fn a_title(saying: &str) -> SceneTitle {
    SceneTitle::new(saying).expect("a plain title is fine")
}

pub fn an_idea(named: &str) -> IdeaLink {
    IdeaLink::from(named)
}

pub async fn an_empty_scene(store: &Committing<'_, impl SceneStore>, id: SceneId) {
    store
        .create(&Scene::empty(id, a_project()))
        .await
        .expect("create should succeed");
}

macro_rules! conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! bench_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::suite::bench_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone_and_told_to_nobody
        );
        $crate::suite::conformance_case!($workbench, create_then_load_returns_the_prose);
        $crate::suite::conformance_case!(
            $workbench,
            writing_leaves_a_scene_owing_its_count_until_the_count_is_told
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_count_as_of_an_older_version_leaves_the_newer_writing_owed
        );
        $crate::suite::conformance_case!($workbench, the_version_of_a_missing_scene_is_not_found);
        $crate::suite::conformance_case!(
            $workbench,
            a_transaction_is_told_the_version_it_moved_the_scene_to
        );
        $crate::suite::conformance_case!(
            $workbench,
            the_version_within_a_transaction_of_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            the_prose_version_of_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            the_prose_and_the_scene_count_their_versions_apart
        );
        $crate::suite::conformance_case!($workbench, a_write_rolled_back_owes_no_count);
        $crate::suite::conformance_case!($workbench, an_empty_scene_can_be_stored);
        $crate::suite::conformance_case!($workbench, load_missing_scene_is_not_found);
        $crate::suite::conformance_case!($workbench, create_rejects_a_duplicate_id);
        $crate::suite::conformance_case!(
            $workbench,
            a_rejected_create_leaves_the_stored_scene_untouched
        );
        $crate::suite::conformance_case!($workbench, absorb_missing_scene_is_not_found);
        $crate::suite::conformance_case!($workbench, absorbed_updates_are_visible_on_load);
        $crate::suite::conformance_case!(
            $workbench,
            absorbing_the_same_update_twice_changes_nothing
        );
        $crate::suite::conformance_case!($workbench, updates_absorbed_in_either_order_converge);
        $crate::suite::conformance_case!(
            $workbench,
            an_unusable_update_is_refused_and_changes_nothing
        );
        $crate::suite::conformance_case!($workbench, delete_removes_the_scene);
        $crate::suite::conformance_case!($workbench, delete_missing_scene_is_not_found);
        $crate::suite::conformance_case!($workbench, a_loaded_scene_still_knows_its_project);
        $crate::suite::conformance_case!($workbench, a_project_lists_its_own_scenes_in_order);
        $crate::suite::conformance_case!($workbench, another_project_sees_none_of_them);
        $crate::suite::conformance_case!($workbench, listing_resumes_after_the_cursor);
        $crate::suite::conformance_case!($workbench, listing_past_the_last_scene_is_empty);
        $crate::suite::conformance_case!(
            $workbench,
            every_scene_is_paged_through_in_order_whatever_its_project
        );
        $crate::suite::conformance_case!($workbench, a_deleted_scene_leaves_the_listing);
        $crate::suite::conformance_case!($workbench, a_new_scene_starts_untitled);
        $crate::suite::conformance_case!(
            $workbench,
            a_trashed_scene_stays_in_the_trash_until_it_is_restored
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_in_the_trash_owes_nothing_until_it_is_restored
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_trashed_again_stays_until_the_first_time_was_over
        );
        $crate::suite::conformance_case!(
            $workbench,
            restoring_a_scene_not_in_the_trash_changes_nothing
        );
        $crate::suite::conformance_case!(
            $workbench,
            trashing_or_restoring_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_in_the_trash_is_still_swept_and_deleted
        );
        $crate::suite::conformance_case!(
            $workbench,
            trashing_in_a_dropped_transaction_leaves_the_scene_out_of_the_trash
        );
        $crate::suite::conformance_case!($workbench, a_retitled_scene_keeps_its_title);
        $crate::suite::conformance_case!($workbench, retitling_a_missing_scene_is_not_found);
        $crate::suite::conformance_case!($workbench, retitling_leaves_the_text_as_it_was);
        $crate::suite::conformance_case!($workbench, a_title_survives_further_writing);
        $crate::suite::conformance_case!(
            $workbench,
            announcing_a_word_count_for_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            announcing_an_opening_for_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            announcing_the_images_of_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!(
            $workbench,
            announcing_the_text_of_a_missing_scene_is_not_found
        );
        $crate::suite::conformance_case!($workbench, a_new_scene_has_no_linked_ideas);
        $crate::suite::conformance_case!(
            $workbench,
            linked_ideas_come_back_in_the_order_they_were_linked
        );
        $crate::suite::conformance_case!($workbench, linking_the_same_idea_twice_is_one_link);
        $crate::suite::conformance_case!($workbench, unlinking_takes_away_only_that_idea);
        $crate::suite::conformance_case!($workbench, unlinking_an_idea_never_linked_is_harmless);
        $crate::suite::conformance_case!($workbench, linking_to_a_missing_scene_is_not_found);
        $crate::suite::conformance_case!(
            $workbench,
            unlinking_an_idea_everywhere_reaches_every_scene
        );
        $crate::suite::conformance_case!($workbench, links_survive_further_writing);
        $crate::suite::conformance_case!($workbench, linking_leaves_the_title_and_the_text_alone);
        $crate::suite::bench_case!($workbench, linking_an_idea_enqueues_one_message);
        $crate::suite::bench_case!(
            $workbench,
            unlinking_enqueues_only_for_a_link_that_was_there
        );
        $crate::suite::bench_case!(
            $workbench,
            every_change_to_the_title_or_links_of_a_scene_counts_up
        );
        $crate::suite::bench_case!(
            $workbench,
            announcing_a_word_count_enqueues_it_with_the_project_and_version_of_the_scene
        );
        $crate::suite::bench_case!(
            $workbench,
            announcing_a_word_count_is_not_a_change_to_the_scene
        );
        $crate::suite::bench_case!($workbench, deleting_a_scene_enqueues_a_message);
        $crate::suite::bench_case!($workbench, trashing_and_restoring_are_told_once_each);
        $crate::suite::bench_case!(
            $workbench,
            a_text_told_again_leaves_only_its_newest_of_those_published
        );
        $crate::suite::bench_case!(
            $workbench,
            a_deleted_scene_keeps_nothing_it_published_but_its_deletion
        );
        $crate::suite::bench_case!($workbench, a_refused_change_enqueues_nothing);
        $crate::suite::bench_case!($workbench, writing_enqueues_nothing);
        $crate::suite::bench_case!($workbench, creating_a_scene_is_announced_with_its_project);
        $crate::suite::bench_case!(
            $workbench,
            a_retitle_is_announced_with_its_title_and_version
        );
        $crate::suite::bench_case!(
            $workbench,
            announcing_an_opening_enqueues_it_with_the_project_and_version_of_the_scene
        );
        $crate::suite::bench_case!(
            $workbench,
            announcing_the_images_enqueues_them_with_the_project_and_version_of_the_scene
        );
        $crate::suite::bench_case!(
            $workbench,
            announcing_the_text_enqueues_it_with_the_project_and_version_of_the_scene
        );
    };
}

macro_rules! table_tests {
    ($workbench:ty) => {
        $crate::suite::bench_case!(
            $workbench,
            an_update_is_one_row_and_never_rewrites_the_scene
        );
        $crate::suite::bench_case!(
            $workbench,
            a_tail_longer_than_we_keep_is_collapsed_into_a_snapshot
        );
        $crate::suite::bench_case!($workbench, compacting_a_short_tail_does_nothing);
        $crate::suite::bench_case!(
            $workbench,
            compacting_a_scene_that_was_never_created_is_not_found
        );
        $crate::suite::bench_case!($workbench, an_update_nothing_can_read_writes_no_row);
        $crate::suite::bench_case!(
            $workbench,
            an_update_for_a_scene_that_does_not_exist_writes_no_row
        );
        $crate::suite::bench_case!($workbench, deleting_a_scene_takes_its_updates_with_it);
        $crate::suite::bench_case!(
            $workbench,
            a_scene_survives_being_reloaded_by_a_store_that_never_saw_the_writes
        );
        $crate::suite::bench_case!($workbench, deleting_a_scene_takes_its_links_with_it);
        $crate::suite::bench_case!(
            $workbench,
            a_tail_exactly_as_long_as_we_keep_is_left_as_it_is
        );
    };
}

pub(crate) use {bench_case, conformance_case, conformance_tests, table_tests};
