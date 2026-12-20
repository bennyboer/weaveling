use access::{HearsAccess, Role};
use assets_contract::{AssetDTO, AssetUseDTO, HolderDTO, purpose};
use assets_core::{AssetId, AssetUse, AssetsError, Holder, Purpose, ReadingCopyLink};
use assets_messaging::{LetGuestsSeeListener, RememberReadingCopyImagesListener};
use axum::http::StatusCode;
use axum_test::TestServer;
use eventsourcing::{AccountId, Agent, GuestId, Version};
use messaging::{Listener, Message, RoutingKey};
use readings_contract::{DELETED, EXTENDED, MADE};
use serde_json::{Value, json};

use crate::names_heard::inboxed;
use crate::wiring::{self, THE_LOOM, THE_WEFT, Wired};

const A_PHOTO: &[u8] = b"the bytes of a photo, as uploaded";
const FOR_LENA: &str = "copy_for_lena";

/// The readings telling of the copy for Lena, as they publish it, made in a project.
fn told(routing: &str, version: u64, event: Value, project: &str) -> Message {
    Message::opening(
        RoutingKey::parse(routing).expect("a declared key"),
        json!({
            "event": event,
            "aggregate": { "id": FOR_LENA, "kind": "reading_copy", "version": version },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": project },
        }),
        clock::at(1_700_000_000),
    )
}

fn made_showing(project: &str, images: &[&AssetId]) -> Message {
    told(
        MADE,
        1,
        json!({
            "version": 0,
            "name": "MADE",
            "copy_name": "For Lena",
            "extent": { "kind": "book" },
            "open_until": null,
            "deleted_on": null,
            "assets": images.iter().map(ToString::to_string).collect::<Vec<_>>(),
        }),
        project,
    )
}

fn deleted() -> Message {
    told(
        DELETED,
        2,
        json!({ "version": 1, "name": "DELETED" }),
        THE_LOOM,
    )
}

async fn heard(wired: &Wired, message: Message) {
    inboxed(RememberReadingCopyImagesListener::new(wired.assets.clone()))
        .handle(&message)
        .await
        .expect("what a reading copy shows is taken in");
}

async fn a_photo_in(wired: &Wired, project: &str) -> AssetId {
    wired
        .assets
        .upload_into(project, A_PHOTO.to_vec(), &wiring::ada())
        .await
        .expect("an author uploads")
        .0
}

/// What the asset is used for, as Ada is told.
async fn used_as(wired: &Wired, id: &AssetId) -> Vec<AssetUse> {
    wired
        .assets
        .asset(&id.to_string(), &wiring::ada())
        .await
        .expect("Ada sees the asset")
        .1
}

fn in_the_copy_for_lena() -> AssetUse {
    AssetUse {
        purpose: Purpose::ReadingCopyImage,
        by: Holder::ReadingCopy(ReadingCopyLink::from(FOR_LENA)),
    }
}

#[tokio::test]
async fn the_listener_hears_a_reading_copy_made_and_deleted() {
    // given: the listener
    let wired = wiring::a_workbench().await;
    let listener = inboxed(RememberReadingCopyImagesListener::new(wired.assets.clone()));

    // expect: it hears both
    for routing in [MADE, DELETED] {
        assert!(
            listener.hears(&RoutingKey::parse(routing).expect("a declared key")),
            "{routing}"
        );
    }
}

#[tokio::test]
async fn an_image_a_reading_copy_shows_cannot_be_deleted_until_the_copy_is() {
    // given: a photo in the loom
    let wired = wiring::a_workbench().await;
    let photo = a_photo_in(&wired, THE_LOOM).await;

    // when: a reading copy of the loom showing it is made
    heard(&wired, made_showing(THE_LOOM, &[&photo])).await;
    // then: it is in use by the copy
    assert_eq!(used_as(&wired, &photo).await, vec![in_the_copy_for_lena()]);
    // and: deleting it is refused
    let refused = wired
        .assets
        .delete(&photo.to_string(), &wiring::ada())
        .await;
    assert!(matches!(refused, Err(AssetsError::InUse)), "{refused:?}");

    // when: the copy is deleted, and its making is heard once more, late
    heard(&wired, deleted()).await;
    heard(&wired, made_showing(THE_LOOM, &[&photo])).await;
    // then: it is in use no more
    assert!(
        used_as(&wired, &photo).await.is_empty(),
        "a copy deleted lets go of its images for good"
    );
    // and: it can be deleted
    wired
        .assets
        .delete(&photo.to_string(), &wiring::ada())
        .await
        .expect("an image no copy shows is deleted");
}

#[tokio::test]
async fn the_route_tells_that_a_reading_copy_shows_an_image() {
    // given: a photo in the loom shown by a reading copy, the routes for Ada
    let wired = wiring::a_workbench().await;
    let photo = a_photo_in(&wired, THE_LOOM).await;
    heard(&wired, made_showing(THE_LOOM, &[&photo])).await;
    let hers = TestServer::new(assets_rest::router(wired.assets.clone()).served_as(wiring::ada()));

    // when: she asks for the asset
    let told: AssetDTO = hers.get(&format!("/assets/{photo}")).await.json();

    // then: it says the copy shows it
    assert_eq!(
        told.uses,
        vec![AssetUseDTO {
            purpose: purpose::READING_COPY_IMAGE.to_owned(),
            by: HolderDTO::ReadingCopy(FOR_LENA.to_owned()),
        }]
    );
}

#[tokio::test]
async fn a_reading_copy_keeps_only_images_of_its_own_project() {
    // given: Ada also runs the weft, and a photo in it
    let wired = wiring::a_workbench().await;
    wired
        .assets
        .remember_role(
            None,
            THE_WEFT,
            &AccountId::from("account_ada"),
            Version::of(3),
            Some(Role::Owner),
        )
        .await
        .expect("remembering should succeed");
    let in_the_weft = a_photo_in(&wired, THE_WEFT).await;

    // when: a reading copy of the loom is told to show it
    heard(&wired, made_showing(THE_LOOM, &[&in_the_weft])).await;

    // then: it is not in use
    assert!(
        used_as(&wired, &in_the_weft).await.is_empty(),
        "a copy may not keep another project's image from being deleted"
    );
}

/// The guests telling that a guest joined the copy for lena.
fn joined_for_lena(guest: &str) -> Message {
    Message::opening(
        RoutingKey::parse(guests_contract::JOINED).expect("a declared key"),
        json!({
            "event": {
                "version": 0,
                "name": "JOINED",
                "invitation": "guest_invitation_1",
                "subject": format!("reading_copy:{FOR_LENA}"),
                "guest_name": "Priya",
            },
            "aggregate": { "id": guest, "kind": "guest", "version": 1 },
            "agent": { "kind": "guest", "id": guest },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": THE_LOOM },
        }),
        clock::at(1_700_000_000),
    )
}

fn as_guest(wired: &Wired, guest: &str) -> TestServer {
    TestServer::new(
        assets_rest::router(wired.assets.clone()).served_as(Agent::Guest(GuestId::from(guest))),
    )
}

/// The guests telling that an account outside the project joined the copy for lena as itself.
fn account_joined_for_lena(account: &str) -> Message {
    Message::opening(
        RoutingKey::parse(guests_contract::JOINED).expect("a declared key"),
        json!({
            "event": {
                "version": 0,
                "name": "JOINED",
                "invitation": "guest_invitation_1",
                "subject": format!("reading_copy:{FOR_LENA}"),
                "account": account,
            },
            "aggregate": { "id": "guest_of_marta", "kind": "guest", "version": 1 },
            "agent": { "kind": "account", "id": account },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": THE_LOOM },
        }),
        clock::at(1_700_000_000),
    )
}

#[tokio::test]
async fn an_account_that_joined_a_copy_sees_the_images_it_shows_and_nothing_else_of_the_project() {
    // given: two photos in the loom, the copy for lena showing one of them,
    // and marta, an account outside the project, who joined it as herself
    let wired = wiring::a_workbench().await;
    let (shown, not_shown) = (
        a_photo_in(&wired, THE_LOOM).await,
        a_photo_in(&wired, THE_LOOM).await,
    );
    heard(&wired, made_showing(THE_LOOM, &[&shown])).await;
    inboxed(LetGuestsSeeListener::new(wired.assets.clone()))
        .handle(&account_joined_for_lena("account_marta"))
        .await
        .expect("an account that joined is taken in");
    let marta = TestServer::new(
        assets_rest::router(wired.assets.clone())
            .served_as(Agent::Account(AccountId::from("account_marta"))),
    );

    // when: she asks for each photo
    let seen = marta.get(&format!("/assets/{shown}/content")).await;
    let unseen = marta.get(&format!("/assets/{not_shown}/content")).await;

    // then: she gets the one the copy shows, and finds the other not there
    seen.assert_status_ok();
    unseen.assert_status(StatusCode::NOT_FOUND);

    // when: the copy is deleted
    heard(&wired, deleted()).await;

    // then: she sees the photo no more
    marta
        .get(&format!("/assets/{shown}/content"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

/// The guests telling that a guest was shut out of the copy for lena, at a version of the guest.
fn shut_out_of_lena_s(guest: &str) -> Message {
    Message::opening(
        RoutingKey::parse(guests_contract::SHUT_OUT).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": "SHUT_OUT" },
            "aggregate": { "id": guest, "kind": "guest", "version": 2 },
            "agent": { "kind": "account", "id": "account_ada" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": { "project": THE_LOOM, "subject": format!("reading_copy:{FOR_LENA}") },
        }),
        clock::at(1_700_000_000),
    )
}

#[tokio::test]
async fn a_guest_shut_out_sees_the_images_of_their_copy_no_more() {
    // given: a photo the copy for lena shows, and priya, who joined it
    let wired = wiring::a_workbench().await;
    let shown = a_photo_in(&wired, THE_LOOM).await;
    heard(&wired, made_showing(THE_LOOM, &[&shown])).await;
    let letting = inboxed(LetGuestsSeeListener::new(wired.assets.clone()));
    letting
        .handle(&joined_for_lena("guest_priya"))
        .await
        .expect("a guest who joined is taken in");
    let priya = as_guest(&wired, "guest_priya");
    priya
        .get(&format!("/assets/{shown}/content"))
        .await
        .assert_status_ok();

    // when: she is shut out
    letting
        .handle(&shut_out_of_lena_s("guest_priya"))
        .await
        .expect("a guest shut out is taken in");

    // then: the photo is not there for her
    priya
        .get(&format!("/assets/{shown}/content"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

/// The copy for lena told made in the loom, showing an image, open until a day after it was made.
fn made_open_for_a_day(image: &AssetId) -> Message {
    told(
        MADE,
        1,
        json!({
            "version": 0,
            "name": "MADE",
            "copy_name": "For Lena",
            "extent": { "kind": "book" },
            "open_until": clock::text::to_text(clock::at(1_700_000_000 + 24 * 60 * 60)),
            "deleted_on": null,
            "assets": [image.to_string()],
        }),
        THE_LOOM,
    )
}

/// The copy for lena told extended to stay open a week after it was made.
fn extended_for_a_week() -> Message {
    told(
        EXTENDED,
        2,
        json!({
            "version": 0,
            "name": "EXTENDED",
            "open_until": clock::text::to_text(clock::at(1_700_000_000 + 7 * 24 * 60 * 60)),
            "deleted_on": null,
        }),
        THE_LOOM,
    )
}

#[tokio::test]
async fn once_their_copy_closes_a_guest_sees_its_images_no_more_until_it_is_extended() {
    // given: a photo the copy for lena shows while it is open for a day, and priya, who joined it
    let wired = wiring::a_workbench().await;
    let shown = a_photo_in(&wired, THE_LOOM).await;
    heard(&wired, made_open_for_a_day(&shown)).await;
    inboxed(LetGuestsSeeListener::new(wired.assets.clone()))
        .handle(&joined_for_lena("guest_priya"))
        .await
        .expect("a guest who joined is taken in");
    let priya = as_guest(&wired, "guest_priya");
    let content = format!("/assets/{shown}/content");
    priya.get(&content).await.assert_status_ok();

    // when: two days pass, and the copy closes
    wired.clock.set(clock::at(1_700_000_000 + 2 * 24 * 60 * 60));

    // then: the photo is not there for her
    priya
        .get(&content)
        .await
        .assert_status(StatusCode::NOT_FOUND);

    // when: the copy is extended for a week
    heard(&wired, extended_for_a_week()).await;

    // then: she sees it again
    priya.get(&content).await.assert_status_ok();
}

#[tokio::test]
async fn while_its_project_lies_in_the_trash_a_guest_sees_the_images_of_their_copy_no_more() {
    // given: a photo the copy for lena shows, and priya, who joined it
    let wired = wiring::a_workbench().await;
    let shown = a_photo_in(&wired, THE_LOOM).await;
    heard(&wired, made_showing(THE_LOOM, &[&shown])).await;
    inboxed(LetGuestsSeeListener::new(wired.assets.clone()))
        .handle(&joined_for_lena("guest_priya"))
        .await
        .expect("a guest who joined is taken in");
    let priya = as_guest(&wired, "guest_priya");
    let content = format!("/assets/{shown}/content");

    // when: the loom is put in the trash
    wired
        .assets
        .remember_trash(None, THE_LOOM, Version::of(1), true)
        .await
        .expect("remembering should succeed");

    // then: the photo is not there for her
    priya
        .get(&content)
        .await
        .assert_status(StatusCode::NOT_FOUND);

    // when: the loom is taken out of the trash again
    wired
        .assets
        .remember_trash(None, THE_LOOM, Version::of(2), false)
        .await
        .expect("remembering should succeed");

    // then: she sees it again
    priya.get(&content).await.assert_status_ok();
}

#[tokio::test]
async fn a_guest_sees_the_images_their_copy_shows_and_nothing_else() {
    // given: two photos in the loom, the copy for lena showing one of them, and priya, who joined it
    let wired = wiring::a_workbench().await;
    let (shown, not_shown) = (
        a_photo_in(&wired, THE_LOOM).await,
        a_photo_in(&wired, THE_LOOM).await,
    );
    heard(&wired, made_showing(THE_LOOM, &[&shown])).await;
    inboxed(LetGuestsSeeListener::new(wired.assets.clone()))
        .handle(&joined_for_lena("guest_priya"))
        .await
        .expect("a guest who joined is taken in");
    let priya = as_guest(&wired, "guest_priya");

    // when: she asks for each photo
    let seen = priya.get(&format!("/assets/{shown}/content")).await;
    let unseen = priya.get(&format!("/assets/{not_shown}/content")).await;

    // then: she gets the one her copy shows, and finds the other not there
    seen.assert_status_ok();
    unseen.assert_status(StatusCode::NOT_FOUND);
    // and: a guest who joined nothing finds neither
    as_guest(&wired, "guest_mallory")
        .get(&format!("/assets/{shown}/content"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: nothing else of the assets admits her, not even what the photo she sees is
    priya
        .get(&format!("/assets/{shown}"))
        .await
        .assert_status(StatusCode::UNAUTHORIZED);

    // when: the copy is deleted
    heard(&wired, deleted()).await;

    // then: she sees the photo no more
    priya
        .get(&format!("/assets/{shown}/content"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}
