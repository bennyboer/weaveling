use assets_contract::OwnerDTO;
use assets_core::{AssetId, Holders, UploadsSorted};
use assets_messaging::{SWEEP_OWNER, SweepAssetsOfDeletedOwnerListener, SweepOwnerDTO};
use messaging::{Listener, Message, RoutingKey};
use projects_contract::RENAMED;

use crate::names_heard::{
    ada_deleted, ada_signed_up, inboxed, people, project_names, the_loom_deleted,
};
use crate::wiring::{self, THE_LOOM, Wired};

const A_PHOTO: &[u8] = b"the bytes of a photo, as uploaded";

/// Ada uploads a photo into the loom and a portrait of her own.
async fn ada_having_uploaded() -> (Wired, AssetId, AssetId) {
    let wired = wiring::a_workbench().await;
    let (photo, _) = wired
        .assets
        .upload_into(THE_LOOM, A_PHOTO.to_vec(), &wiring::ada())
        .await
        .expect("an author uploads");
    let (portrait, _) = wired
        .assets
        .upload_as_own(A_PHOTO.to_vec(), &wiring::ada())
        .await
        .expect("an account uploads its own");

    (wired, photo, portrait)
}

/// Whether Ada can still fetch the asset.
async fn still_there(wired: &Wired, id: &AssetId) -> bool {
    wired
        .assets
        .content(&id.to_string(), None, &wiring::ada())
        .await
        .is_ok()
}

/// Hands every follow-up queued so far to the sweep listener.
async fn swept(wired: &Wired, follow_ups: &[Message]) {
    let sweeping = SweepAssetsOfDeletedOwnerListener::new(wired.assets.clone());
    for follow_up in follow_ups {
        sweeping
            .handle(follow_up)
            .await
            .expect("a sweep is taken in");
    }
}

fn swept_owner(follow_up: &Message) -> OwnerDTO {
    follow_up
        .payload_as::<SweepOwnerDTO>()
        .expect("a sweep is shaped as declared")
        .owner
}

#[tokio::test]
async fn the_sweep_listener_hears_the_sweep_and_not_the_deletions() {
    // given: the sweep listener
    let wired = wiring::a_workbench().await;
    let sweeping = SweepAssetsOfDeletedOwnerListener::new(wired.assets.clone());

    // expect: it hears a sweep
    assert!(sweeping.hears(&RoutingKey::parse(SWEEP_OWNER).expect("a declared key")));
    // and: not the deletions themselves
    for deleted in [accounts_contract::DELETED, projects_contract::DELETED] {
        assert!(
            !sweeping.hears(&RoutingKey::parse(deleted).expect("a declared key")),
            "the sweep waits until the deletion was heard and committed"
        );
    }
}

#[tokio::test]
async fn the_assets_of_a_deleted_project_are_swept() {
    // given: Ada's photo in the loom and her portrait
    let (wired, photo, portrait) = ada_having_uploaded().await;

    // when: the loom's deletion is heard
    inboxed(project_names(&wired))
        .handle(&the_loom_deleted(4))
        .await
        .expect("a deletion is taken in");

    // then: the loom's sweep is asked for, once
    let follow_ups = wired.follow_ups().await;
    assert_eq!(follow_ups.len(), 1);
    assert_eq!(follow_ups[0].routing.to_string(), SWEEP_OWNER);
    assert_eq!(
        swept_owner(&follow_ups[0]),
        OwnerDTO::Project(THE_LOOM.to_owned())
    );
    // when: the sweep runs
    swept(&wired, &follow_ups).await;
    // then: the photo is gone, and the portrait is still there
    assert!(!still_there(&wired, &photo).await);
    assert!(still_there(&wired, &portrait).await);
}

#[tokio::test]
async fn the_own_assets_of_a_deleted_account_are_swept_but_not_its_uploads_into_projects() {
    // given: Ada's photo in the loom and her portrait
    let (wired, photo, portrait) = ada_having_uploaded().await;

    // when: Ada's deletion is heard
    inboxed(people(&wired))
        .handle(&ada_deleted(5))
        .await
        .expect("a deletion is taken in");

    // then: the sweep of her own assets is asked for
    let follow_ups = wired.follow_ups().await;
    assert_eq!(follow_ups.len(), 1);
    assert_eq!(
        swept_owner(&follow_ups[0]),
        OwnerDTO::Account("account_ada".to_owned())
    );
    // when: the sweep runs
    swept(&wired, &follow_ups).await;
    // then: her portrait is gone, and the loom keeps her photo
    assert!(!still_there(&wired, &portrait).await);
    assert!(still_there(&wired, &photo).await);
}

#[tokio::test]
async fn a_swept_account_is_counted_for_nothing_named_by_none_of_its_uploads_and_its_limit_goes() {
    // given: Ada's photo in the loom and her portrait, and a limit of her own
    let (wired, photo, _) = ada_having_uploaded().await;
    wired.adas_own_limit(Some(7)).await;

    // when: Ada's deletion is heard and her sweep runs
    inboxed(people(&wired))
        .handle(&ada_deleted(5))
        .await
        .expect("a deletion is taken in");
    swept(&wired, &wired.follow_ups().await).await;

    // then: she is counted for nothing, and no account is listed as holding anything
    assert_eq!(wired.usage().await.account, 0);
    assert!(wired.held(Holders::Accounts, None).await.is_empty());
    // and: the loom still holds her photo, which no longer names her
    assert!(still_there(&wired, &photo).await);
    assert_eq!(wired.held(Holders::Projects, None).await.len(), 1);
    let listed = wired
        .assets
        .uploads_of(UploadsSorted::Newest, None, None, 10, &wiring::ada())
        .await
        .expect("listing should succeed");
    assert!(
        listed.listed.is_empty(),
        "nothing is told to be hers any more"
    );
    // and: her own limit is gone, so the limit of every account holds again
    assert_eq!(
        wired
            .assets
            .usage_of(&wiring::ada())
            .await
            .expect("asking should succeed")
            .most,
        wired
            .assets
            .usage_of(&wiring::bo())
            .await
            .expect("asking should succeed")
            .most
    );
}

#[tokio::test]
async fn a_sign_up_or_a_rename_asks_for_no_sweep() {
    // given: Ada's uploads
    let (wired, ..) = ada_having_uploaded().await;

    // when: her sign-up and a renaming of the loom are heard
    inboxed(people(&wired))
        .handle(&ada_signed_up(1, "Ada Lovelace", "ada@example.com"))
        .await
        .expect("a sign-up is taken in");
    inboxed(project_names(&wired))
        .handle(&crate::names_heard::the_loom_named(RENAMED, 2, "Loom"))
        .await
        .expect("a renaming is taken in");

    // then: no sweep is asked for
    assert!(wired.follow_ups().await.is_empty());
}
