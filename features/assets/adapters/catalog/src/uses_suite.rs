use std::collections::{BTreeSet, HashMap, HashSet};

use assets_core::{
    AssetId, AssetUse, AssetUses, Holder, LAST_VERSION, Purpose, ReadingCopyLink, SceneLink,
};
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transacting::{Transaction, Transactions};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: AssetUses;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn an_asset(seconds: i64) -> AssetId {
    AssetId::generate(
        ids::OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment"),
    )
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment")
}

fn account(id: &str) -> Holder {
    Holder::Account(AccountId::from(id))
}

fn picture_of(id: &str) -> AssetUse {
    AssetUse {
        purpose: Purpose::AccountPicture,
        by: account(id),
    }
}

fn picture_of_ada() -> AssetUse {
    picture_of("account_ada")
}

fn scene(id: &str) -> Holder {
    Holder::Scene(SceneLink::from(id))
}

fn image_in(id: &str) -> AssetUse {
    AssetUse {
        purpose: Purpose::SceneImage,
        by: scene(id),
    }
}

async fn begun<W: Workbench>(bench: &W) -> Transaction {
    bench
        .transactions()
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

async fn told<W: Workbench>(
    bench: &W,
    purpose: Purpose,
    by: &Holder,
    assets: &[AssetId],
    version: Version,
    seconds: i64,
) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .keep_uses(
            &mut transaction,
            purpose,
            by,
            &assets.iter().copied().collect(),
            version,
            at(seconds),
        )
        .await
        .expect("storing the uses should succeed");
    finished(transaction).await;
}

async fn used<W: Workbench>(bench: &W, asset: &AssetId, holder: &str, version: u64) {
    told(
        bench,
        Purpose::AccountPicture,
        &account(holder),
        &[*asset],
        Version::of(version),
        0,
    )
    .await;
}

async fn stopped<W: Workbench>(bench: &W, holder: &str, version: u64, seconds: i64) {
    told(
        bench,
        Purpose::AccountPicture,
        &account(holder),
        &[],
        Version::of(version),
        seconds,
    )
    .await;
}

async fn held_in<W: Workbench>(bench: &W, holder: &str, images: &[AssetId], version: u64) {
    told(
        bench,
        Purpose::SceneImage,
        &scene(holder),
        images,
        Version::of(version),
        0,
    )
    .await;
}

async fn uses<W: Workbench>(bench: &W, assets: &[AssetId]) -> HashSet<(AssetId, AssetUse)> {
    let mut transaction = begun(bench).await;
    let uses = bench
        .store()
        .uses_of(&mut transaction, assets)
        .await
        .expect("asking should succeed");
    finished(transaction).await;

    uses.into_iter().collect()
}

async fn forgotten<W: Workbench>(bench: &W, before: i64, at_most: u64) -> u64 {
    let mut transaction = begun(bench).await;
    let forgotten = bench
        .store()
        .forget_tombstones_laid_before(&mut transaction, at(before), at_most)
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    forgotten
}

pub async fn nothing_is_used_where_nothing_was_told<W: Workbench>(bench: &W) {
    // expect: no asset is used, and asking about none tells none
    assert!(uses(bench, &[an_asset(1)]).await.is_empty());
    assert!(uses(bench, &[]).await.is_empty());
}

pub async fn a_use_is_found_by_its_asset_and_another_by_its_own<W: Workbench>(bench: &W) {
    // given: Ada's picture is one asset, Bo's another, and a third is used by nobody
    let (hers, his, nobody_s) = (an_asset(1), an_asset(2), an_asset(3));
    used(bench, &hers, "account_ada", 2).await;
    used(bench, &his, "account_bo", 2).await;

    // when: the three are asked about
    let found = uses(bench, &[hers, his, nobody_s]).await;

    // then: each used one is found with its use, and the third not at all
    assert_eq!(
        found,
        HashSet::from([(hers, picture_of_ada()), (his, picture_of("account_bo")),])
    );
}

pub async fn a_newer_use_replaces_the_older_and_an_older_heard_late_changes_nothing<
    W: Workbench,
>(
    bench: &W,
) {
    // given: Ada's first picture, then a second at a later version
    let (first, second) = (an_asset(1), an_asset(2));
    used(bench, &first, "account_ada", 2).await;
    used(bench, &second, "account_ada", 3).await;

    // when: the first is told again, late, at its older version
    used(bench, &first, "account_ada", 2).await;

    // then: only the second is used
    assert_eq!(
        uses(bench, &[first, second]).await,
        HashSet::from([(second, picture_of_ada())])
    );
}

pub async fn a_use_stopped_is_found_no_more_and_not_brought_back_late<W: Workbench>(bench: &W) {
    // given: Ada's picture, then no picture at a later version
    let picture = an_asset(1);
    used(bench, &picture, "account_ada", 2).await;
    stopped(bench, "account_ada", 3, 1_000).await;

    // then: the picture is used no more
    assert!(uses(bench, &[picture]).await.is_empty());
    // when: the use is told again, late, at its older version
    used(bench, &picture, "account_ada", 2).await;
    // then: it stays unused
    assert!(uses(bench, &[picture]).await.is_empty());
    // when: a newer picture comes
    used(bench, &picture, "account_ada", 4).await;
    // then: it is used again
    assert_eq!(
        uses(bench, &[picture]).await,
        HashSet::from([(picture, picture_of_ada())])
    );
}

pub async fn tombstones_laid_long_ago_are_let_go_and_recent_ones_still_guard<W: Workbench>(
    bench: &W,
) {
    // given: Ada stopped using a picture long ago, Bo lately, and Grace still uses one
    let (hers, his, grace_s) = (an_asset(1), an_asset(2), an_asset(3));
    used(bench, &hers, "account_ada", 2).await;
    stopped(bench, "account_ada", 3, 1_000).await;
    used(bench, &his, "account_bo", 2).await;
    stopped(bench, "account_bo", 3, 5_000).await;
    used(bench, &grace_s, "account_grace", 2).await;

    // when: the tombstones laid before a time between the two are let go
    let let_go = forgotten(bench, 3_000, 10).await;

    // then: Ada's alone is let go
    assert_eq!(let_go, 1);
    // and: a late word on Ada's old picture brings it back, while Bo's is still guarded
    used(bench, &hers, "account_ada", 2).await;
    used(bench, &his, "account_bo", 2).await;
    assert_eq!(
        uses(bench, &[hers, his, grace_s]).await,
        HashSet::from([
            (hers, picture_of_ada()),
            (grace_s, picture_of("account_grace")),
        ])
    );
    // and: a use never stopped is no tombstone
    assert_eq!(forgotten(bench, 10_000, 10).await, 1);
}

pub async fn a_use_told_in_a_transaction_that_is_dropped_is_not_kept<W: Workbench>(bench: &W) {
    // given: a use told in a transaction that is dropped
    let picture = an_asset(1);
    {
        let mut transaction = begun(bench).await;
        bench
            .store()
            .keep_uses(
                &mut transaction,
                Purpose::AccountPicture,
                &account("account_ada"),
                &BTreeSet::from([picture]),
                Version::of(2),
                at(0),
            )
            .await
            .expect("storing a use should succeed");
    }

    // expect: nothing is used
    assert!(uses(bench, &[picture]).await.is_empty());
}

pub async fn a_set_is_kept_and_told_by_each_of_its_assets<W: Workbench>(bench: &W) {
    // given: a scene holding two images, and a third image nobody holds
    let (loom, weft, nobody_s) = (an_asset(1), an_asset(2), an_asset(3));
    held_in(bench, "scene_dawn", &[loom, weft], 2).await;

    // when: the three are asked about
    let found = uses(bench, &[loom, weft, nobody_s]).await;

    // then: each held one is told as used by the scene, and the third not at all
    assert_eq!(
        found,
        HashSet::from([
            (loom, image_in("scene_dawn")),
            (weft, image_in("scene_dawn"))
        ])
    );
}

pub async fn one_asset_used_by_several_holders_is_told_for_each<W: Workbench>(bench: &W) {
    // given: an image held by two scenes, and shown as Ada's picture
    let image = an_asset(1);
    held_in(bench, "scene_dawn", &[image], 2).await;
    held_in(bench, "scene_dusk", &[image], 5).await;
    used(bench, &image, "account_ada", 3).await;

    // then: each use is told
    assert_eq!(
        uses(bench, &[image]).await,
        HashSet::from([
            (image, image_in("scene_dawn")),
            (image, image_in("scene_dusk")),
            (image, picture_of_ada()),
        ])
    );
    // when: one scene lets go of it
    held_in(bench, "scene_dawn", &[], 3).await;
    // then: the other uses stay
    assert_eq!(
        uses(bench, &[image]).await,
        HashSet::from([(image, image_in("scene_dusk")), (image, picture_of_ada())])
    );
}

pub async fn an_image_a_reading_copy_shows_is_told_as_the_copy_s<W: Workbench>(bench: &W) {
    // given: an image a reading copy shows, and a scene too
    let image = an_asset(1);
    let for_lena = Holder::ReadingCopy(ReadingCopyLink::from("copy_for_lena"));
    told(
        bench,
        Purpose::ReadingCopyImage,
        &for_lena,
        &[image],
        Version::of(1),
        0,
    )
    .await;
    held_in(bench, "scene_dawn", &[image], 2).await;

    // then: both uses are told, the copy's as the copy's
    assert_eq!(
        uses(bench, &[image]).await,
        HashSet::from([
            (
                image,
                AssetUse {
                    purpose: Purpose::ReadingCopyImage,
                    by: for_lena,
                }
            ),
            (image, image_in("scene_dawn")),
        ])
    );
}

pub async fn a_newer_set_replaces_the_older_and_an_older_or_the_same_version_changes_nothing<
    W: Workbench,
>(
    bench: &W,
) {
    // given: a scene holding two images, then one of them and a third at a later version
    let (loom, weft, warp) = (an_asset(1), an_asset(2), an_asset(3));
    held_in(bench, "scene_dawn", &[loom, weft], 2).await;
    held_in(bench, "scene_dawn", &[weft, warp], 3).await;

    // when: the first set is told again, late, at its older version
    held_in(bench, "scene_dawn", &[loom, weft], 2).await;
    // and: another set at the same version as the stored one
    held_in(bench, "scene_dawn", &[loom], 3).await;

    // then: only the newer set is held
    assert_eq!(
        uses(bench, &[loom, weft, warp]).await,
        HashSet::from([
            (weft, image_in("scene_dawn")),
            (warp, image_in("scene_dawn"))
        ]),
        "a set is told whole at a version, so only a newer version may replace it"
    );
}

pub async fn an_empty_set_at_a_newer_version_empties_the_holder_and_is_a_tombstone<W: Workbench>(
    bench: &W,
) {
    // given: a scene holding two images
    let (loom, weft) = (an_asset(1), an_asset(2));
    held_in(bench, "scene_dawn", &[loom, weft], 2).await;

    // when: it is told to hold none at a newer version
    told(
        bench,
        Purpose::SceneImage,
        &scene("scene_dawn"),
        &[],
        Version::of(3),
        1_000,
    )
    .await;

    // then: neither image is used
    assert!(uses(bench, &[loom, weft]).await.is_empty());
    // and: the older set heard late does not bring them back
    held_in(bench, "scene_dawn", &[loom, weft], 2).await;
    assert!(uses(bench, &[loom, weft]).await.is_empty());
    // and: the emptied scene is a tombstone, let go of after its time
    assert_eq!(forgotten(bench, 999, 10).await, 0);
    assert_eq!(forgotten(bench, 1_001, 10).await, 1);
}

pub async fn a_holder_emptied_at_the_last_version_is_never_used_again<W: Workbench>(bench: &W) {
    // given: a scene holding an image, emptied for good
    let image = an_asset(1);
    held_in(bench, "scene_dawn", &[image], 2).await;
    told(
        bench,
        Purpose::SceneImage,
        &scene("scene_dawn"),
        &[],
        LAST_VERSION,
        1_000,
    )
    .await;

    // when: a set is told at a version as high as can be told
    told(
        bench,
        Purpose::SceneImage,
        &scene("scene_dawn"),
        &[image],
        LAST_VERSION,
        2_000,
    )
    .await;

    // then: the image is not used
    assert!(
        uses(bench, &[image]).await.is_empty(),
        "nothing told about a holder gone for good may bring its uses back"
    );
}

async fn reading_copy_kept<W: Workbench>(
    bench: &W,
    copy: &str,
    open_until: Option<OffsetDateTime>,
    version: u64,
) {
    let mut transaction = begun(bench).await;
    bench
        .store()
        .keep_reading_copy(
            &mut transaction,
            &ReadingCopyLink::from(copy),
            open_until,
            Version::of(version),
        )
        .await
        .expect("keeping the time should succeed");
    finished(transaction).await;
}

async fn open_until_of<W: Workbench>(
    bench: &W,
    copies: &[&str],
) -> HashMap<ReadingCopyLink, Option<OffsetDateTime>> {
    let mut transaction = begun(bench).await;
    let asked: Vec<ReadingCopyLink> = copies
        .iter()
        .map(|copy| ReadingCopyLink::from(*copy))
        .collect();
    let open_until = bench
        .store()
        .open_until_of(&mut transaction, &asked)
        .await
        .expect("asking should succeed");
    finished(transaction).await;

    open_until
}

pub async fn a_copy_is_told_open_until_its_newest_time_and_an_older_one_changes_nothing<
    W: Workbench,
>(
    bench: &W,
) {
    // given: a copy open until a time as made, and one open without end
    reading_copy_kept(bench, "copy_for_lena", Some(at(1_000)), 1).await;
    reading_copy_kept(bench, "copy_for_ada", None, 1).await;

    // when: the first is extended, and then an older time is heard late
    reading_copy_kept(bench, "copy_for_lena", Some(at(2_000)), 2).await;
    reading_copy_kept(bench, "copy_for_lena", Some(at(500)), 1).await;

    // then: each copy is told open until its newest time
    assert_eq!(
        open_until_of(bench, &["copy_for_lena", "copy_for_ada"]).await,
        HashMap::from([
            (ReadingCopyLink::from("copy_for_lena"), Some(at(2_000))),
            (ReadingCopyLink::from("copy_for_ada"), None),
        ])
    );
}

pub async fn a_copy_forgotten_or_never_heard_of_keeps_no_time<W: Workbench>(bench: &W) {
    // given: a copy open until a time, then forgotten as it is deleted
    reading_copy_kept(bench, "copy_gone", Some(at(1_000)), 1).await;
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget_reading_copy(&mut transaction, &ReadingCopyLink::from("copy_gone"))
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    // expect: it is told no more, nor a copy nobody heard of
    assert_eq!(
        open_until_of(bench, &["copy_gone", "copy_nowhere"]).await,
        HashMap::new()
    );
}

pub async fn a_copy_deleted_and_reported_late_stays_forgotten<W: Workbench>(bench: &W) {
    // given: a copy showing an image, open until a time
    let for_lena = Holder::ReadingCopy(ReadingCopyLink::from("copy_for_lena"));
    told(
        bench,
        Purpose::ReadingCopyImage,
        &for_lena,
        &[an_asset(1)],
        Version::of(1),
        0,
    )
    .await;
    reading_copy_kept(bench, "copy_for_lena", Some(at(1_000)), 1).await;
    // and: deleted, its uses ended at the last version and the copy forgotten
    told(
        bench,
        Purpose::ReadingCopyImage,
        &for_lena,
        &[],
        LAST_VERSION,
        2,
    )
    .await;
    let mut transaction = begun(bench).await;
    bench
        .store()
        .forget_reading_copy(&mut transaction, &ReadingCopyLink::from("copy_for_lena"))
        .await
        .expect("forgetting should succeed");
    finished(transaction).await;

    // when: it is reported made and extended late
    reading_copy_kept(bench, "copy_for_lena", Some(at(1_000)), 1).await;
    reading_copy_kept(bench, "copy_for_lena", Some(at(2_000)), 2).await;

    // then: it stays forgotten
    assert_eq!(
        open_until_of(bench, &["copy_for_lena"]).await,
        HashMap::new()
    );
}

#[macro_export]
macro_rules! uses_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::uses_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::uses_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! uses_conformance_tests {
    ($workbench:ty) => {
        $crate::uses_conformance_case!($workbench, nothing_is_used_where_nothing_was_told);
        $crate::uses_conformance_case!(
            $workbench,
            a_use_is_found_by_its_asset_and_another_by_its_own
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_newer_use_replaces_the_older_and_an_older_heard_late_changes_nothing
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_use_stopped_is_found_no_more_and_not_brought_back_late
        );
        $crate::uses_conformance_case!(
            $workbench,
            tombstones_laid_long_ago_are_let_go_and_recent_ones_still_guard
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_use_told_in_a_transaction_that_is_dropped_is_not_kept
        );
        $crate::uses_conformance_case!($workbench, a_set_is_kept_and_told_by_each_of_its_assets);
        $crate::uses_conformance_case!(
            $workbench,
            one_asset_used_by_several_holders_is_told_for_each
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_newer_set_replaces_the_older_and_an_older_or_the_same_version_changes_nothing
        );
        $crate::uses_conformance_case!(
            $workbench,
            an_empty_set_at_a_newer_version_empties_the_holder_and_is_a_tombstone
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_holder_emptied_at_the_last_version_is_never_used_again
        );
        $crate::uses_conformance_case!(
            $workbench,
            an_image_a_reading_copy_shows_is_told_as_the_copy_s
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_copy_is_told_open_until_its_newest_time_and_an_older_one_changes_nothing
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_copy_forgotten_or_never_heard_of_keeps_no_time
        );
        $crate::uses_conformance_case!(
            $workbench,
            a_copy_deleted_and_reported_late_stays_forgotten
        );
    };
}
