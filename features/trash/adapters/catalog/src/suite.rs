use std::ops::Deref;

use eventsourcing::AccountId;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};
use trash_core::{After, CatalogError, Kind, Listed, ProjectLink, TrashList, TrashedComment};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type List: TrashList;

    async fn setup() -> Self;

    fn list(&self) -> &Self::List;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::List> {
        Committing {
            kept: self.list(),
            transactions: self.transactions(),
            tombstones: self.tombstones(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, K> {
    kept: &'a K,
    transactions: &'a dyn Transactions,
    tombstones: &'a dyn Tombstones,
}

impl<K: TrashList> Committing<'_, K> {
    async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn finished(transaction: Transaction) {
        transaction
            .finish()
            .await
            .expect("finishing should succeed");
    }

    async fn put_in(&self, listed: &Listed, version: u64) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept.put_in(&mut transaction, listed, version).await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn take_out(&self, kind: Kind, id: &str, version: u64) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept
            .take_out(&mut transaction, kind, id, &a_project("project_1"), version)
            .await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn forget(&self, kind: Kind, id: &str, at: OffsetDateTime) -> Result<(), CatalogError> {
        let mut transaction = self.begun().await;
        self.kept.forget(&mut transaction, kind, id, at).await?;
        Self::finished(transaction).await;

        Ok(())
    }

    async fn forget_tombstones_laid_before(&self, before: OffsetDateTime) -> u64 {
        let mut transaction = self.begun().await;
        let forgotten = self
            .tombstones
            .forget_laid_before(&mut transaction, before, 100)
            .await
            .expect("forgetting should succeed");
        Self::finished(transaction).await;

        forgotten
    }
}

impl<K> Deref for Committing<'_, K> {
    type Target = K;

    fn deref(&self) -> &K {
        self.kept
    }
}

fn a_project(named: &str) -> ProjectLink {
    ProjectLink::from(named)
}

fn a_thing(kind: Kind, id: &str, trashed_at: i64) -> Listed {
    Listed {
        kind,
        id: id.to_owned(),
        project: a_project("project_1"),
        title: format!("The {id}"),
        deleted_by: Some(AccountId::from("account_ada")),
        trashed_at: clock::at(trashed_at),
        until: clock::at(trashed_at + 30_000),
        comment: None,
    }
}

fn ada() -> AccountId {
    AccountId::from("account_ada")
}

async fn put_in(list: &Committing<'_, impl TrashList>, listed: &Listed, version: u64) {
    list.put_in(listed, version)
        .await
        .expect("putting in should succeed");
}

async fn listed(list: &Committing<'_, impl TrashList>, project: &str) -> Vec<Listed> {
    list.in_project(&a_project(project), Some(&ada()), None, 100)
        .await
        .expect("listing should succeed")
}

pub async fn the_trash_is_listed_in_pages_that_start_after_the_last_one(
    list: &Committing<'_, impl TrashList>,
) {
    // given: three things deleted at once and one deleted before
    let idea = a_thing(Kind::Idea, "idea_1", 2_000);
    let scene_a = a_thing(Kind::Scene, "scene_a", 2_000);
    let scene_b = a_thing(Kind::Scene, "scene_b", 2_000);
    let older = a_thing(Kind::Scene, "scene_0", 1_000);
    for thing in [&scene_b, &older, &idea, &scene_a] {
        put_in(list, thing, 2).await;
    }

    // when: they are listed two at a time, each page after the last thing of the one before
    let first = list
        .in_project(&a_project("project_1"), Some(&ada()), None, 2)
        .await
        .expect("listing should succeed");
    let second = list
        .in_project(
            &a_project("project_1"),
            Some(&ada()),
            Some(&After::of(first.last().expect("the first page holds two"))),
            2,
        )
        .await
        .expect("listing should succeed");
    let third = list
        .in_project(
            &a_project("project_1"),
            Some(&ada()),
            Some(&After::of(
                second.last().expect("the second page holds two"),
            )),
            2,
        )
        .await
        .expect("listing should succeed");

    // then: those deleted at once come by kind and id, then the older one, and nothing after
    assert_eq!(first, vec![idea, scene_a]);
    assert_eq!(second, vec![scene_b, older]);
    assert!(third.is_empty());
}

pub async fn a_project_with_nothing_deleted_lists_nothing(list: &Committing<'_, impl TrashList>) {
    // expect: an empty trash
    assert!(listed(list, "project_1").await.is_empty());
}

pub async fn things_in_the_trash_are_listed_the_newest_first(
    list: &Committing<'_, impl TrashList>,
) {
    // given: a scene deleted, then an idea, then another scene
    let first = a_thing(Kind::Scene, "scene_1", 1_000);
    let second = a_thing(Kind::Idea, "idea_1", 2_000);
    let third = a_thing(Kind::Scene, "scene_2", 3_000);
    for thing in [&second, &first, &third] {
        put_in(list, thing, 2).await;
    }

    // expect: they are listed the newest first, with all that was told of them
    assert_eq!(listed(list, "project_1").await, vec![third, second, first]);
}

pub async fn another_project_sees_none_of_them(list: &Committing<'_, impl TrashList>) {
    // given: a scene in the trash of one project
    put_in(list, &a_thing(Kind::Scene, "scene_1", 1_000), 2).await;

    // expect: another project lists nothing
    assert!(listed(list, "project_2").await.is_empty());
}

pub async fn a_thing_deleted_by_no_account_is_listed_without_one(
    list: &Committing<'_, impl TrashList>,
) {
    // given: an idea deleted by no account
    let idea = Listed {
        deleted_by: None,
        ..a_thing(Kind::Idea, "idea_1", 1_000)
    };

    // when: it is put in
    put_in(list, &idea, 2).await;

    // then: it is listed without one
    assert_eq!(listed(list, "project_1").await, vec![idea]);
}

pub async fn a_comment_is_listed_with_what_else_it_was_and_a_private_one_to_its_writer_alone(
    list: &Committing<'_, impl TrashList>,
) {
    // given: a reply in the copy, with what else it was, and a private comment ada deleted
    let reply = Listed {
        comment: Some(TrashedComment {
            reading_copy: Some("copy_1".to_owned()),
            reply: true,
            replies: 2,
            private: false,
        }),
        ..a_thing(Kind::Comment, "comment_1", 2_000)
    };
    let private = Listed {
        comment: Some(TrashedComment {
            private: true,
            ..TrashedComment::default()
        }),
        ..a_thing(Kind::Comment, "comment_2", 1_000)
    };
    put_in(list, &reply, 2).await;
    put_in(list, &private, 2).await;

    // when: ada and bea each list the trash
    let by_ada = listed(list, "project_1").await;
    let by_bea = list
        .in_project(
            &a_project("project_1"),
            Some(&AccountId::from("account_bea")),
            None,
            100,
        )
        .await
        .expect("listing should succeed");

    // then: ada finds both as told, bea only the reply
    assert_eq!(by_ada, vec![reply.clone(), private]);
    assert_eq!(by_bea, vec![reply]);
}

pub async fn a_restored_thing_is_not_listed(list: &Committing<'_, impl TrashList>) {
    // given: a scene in the trash
    put_in(list, &a_thing(Kind::Scene, "scene_1", 1_000), 2).await;

    // when: it is restored
    list.take_out(Kind::Scene, "scene_1", 3)
        .await
        .expect("taking out should succeed");

    // then: it is not listed
    assert!(listed(list, "project_1").await.is_empty());
}

pub async fn a_late_trashing_does_not_undo_a_newer_restoring(
    list: &Committing<'_, impl TrashList>,
) {
    // given: an idea whose restoring is told before its trashing
    list.take_out(Kind::Idea, "idea_1", 3)
        .await
        .expect("taking out should succeed");

    // when: its trashing arrives late
    put_in(list, &a_thing(Kind::Idea, "idea_1", 1_000), 2).await;

    // then: it is not listed
    assert!(
        listed(list, "project_1").await.is_empty(),
        "the version tells which came last, whatever order they arrive in"
    );
}

pub async fn a_thing_deleted_again_after_being_restored_is_listed_as_deleted_last(
    list: &Committing<'_, impl TrashList>,
) {
    // given: a scene deleted and restored
    put_in(list, &a_thing(Kind::Scene, "scene_1", 1_000), 2).await;
    list.take_out(Kind::Scene, "scene_1", 3)
        .await
        .expect("taking out should succeed");

    // when: it is deleted again later
    let again = a_thing(Kind::Scene, "scene_1", 5_000);
    put_in(list, &again, 4).await;

    // then: it is listed as deleted the second time
    assert_eq!(listed(list, "project_1").await, vec![again]);
}

pub async fn a_scene_and_an_idea_of_the_same_id_are_two_things(
    list: &Committing<'_, impl TrashList>,
) {
    // given: a scene and an idea of the same id in the trash
    let scene = a_thing(Kind::Scene, "same", 1_000);
    let idea = a_thing(Kind::Idea, "same", 2_000);
    put_in(list, &scene, 2).await;
    put_in(list, &idea, 2).await;

    // when: the idea is restored
    list.take_out(Kind::Idea, "same", 3)
        .await
        .expect("taking out should succeed");

    // then: the scene is still listed
    assert_eq!(listed(list, "project_1").await, vec![scene]);
}

pub async fn nothing_told_after_a_thing_was_deleted_for_good_lists_it_again(
    list: &Committing<'_, impl TrashList>,
) {
    // given: an idea in the trash, deleted for good
    let idea = a_thing(Kind::Idea, "idea_1", 1_000);
    put_in(list, &idea, 2).await;
    list.forget(Kind::Idea, "idea_1", clock::at(9_000))
        .await
        .expect("forgetting should succeed");

    // when: a late trashing of a newer version arrives
    put_in(list, &idea, 7).await;

    // then: it is not listed
    assert!(listed(list, "project_1").await.is_empty());
}

pub async fn a_tombstone_is_forgotten_once_old_enough(list: &Committing<'_, impl TrashList>) {
    // given: a scene deleted for good
    list.forget(Kind::Scene, "scene_1", clock::at(9_000))
        .await
        .expect("forgetting should succeed");

    // expect: its tombstone is forgotten only once it was laid before the time given
    assert_eq!(
        list.forget_tombstones_laid_before(clock::at(9_000)).await,
        0
    );
    assert_eq!(
        list.forget_tombstones_laid_before(clock::at(9_001)).await,
        1
    );
}

pub async fn what_was_put_in_within_a_dropped_transaction_is_not_listed(
    list: &Committing<'_, impl TrashList>,
) {
    // given: a scene put in within a transaction
    let mut transaction = list.begun().await;
    list.kept
        .put_in(&mut transaction, &a_thing(Kind::Scene, "scene_1", 1_000), 2)
        .await
        .expect("putting in should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nothing is listed
    assert!(listed(list, "project_1").await.is_empty());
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

macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::suite::conformance_case!($workbench, a_project_with_nothing_deleted_lists_nothing);
        $crate::suite::conformance_case!(
            $workbench,
            things_in_the_trash_are_listed_the_newest_first
        );
        $crate::suite::conformance_case!($workbench, another_project_sees_none_of_them);
        $crate::suite::conformance_case!(
            $workbench,
            the_trash_is_listed_in_pages_that_start_after_the_last_one
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_thing_deleted_by_no_account_is_listed_without_one
        );
        $crate::suite::conformance_case!($workbench, a_restored_thing_is_not_listed);
        $crate::suite::conformance_case!(
            $workbench,
            a_comment_is_listed_with_what_else_it_was_and_a_private_one_to_its_writer_alone
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_late_trashing_does_not_undo_a_newer_restoring
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_thing_deleted_again_after_being_restored_is_listed_as_deleted_last
        );
        $crate::suite::conformance_case!(
            $workbench,
            a_scene_and_an_idea_of_the_same_id_are_two_things
        );
        $crate::suite::conformance_case!(
            $workbench,
            nothing_told_after_a_thing_was_deleted_for_good_lists_it_again
        );
        $crate::suite::conformance_case!($workbench, a_tombstone_is_forgotten_once_old_enough);
        $crate::suite::conformance_case!(
            $workbench,
            what_was_put_in_within_a_dropped_transaction_is_not_listed
        );
    };
}

pub(crate) use {conformance_case, conformance_tests};
