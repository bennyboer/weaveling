use axum::http::StatusCode;
use email::EmailAddress;
use eventsourcing::Version;
use guests_contract::JoinAsGuestRequest;
use guests_core::{
    AccessToken, GuestCatalog, GuestId, GuestInvitationCatalog, GuestInvitationId,
    GuestInvitationSummary, GuestName, GuestSummary, Joiner, KnownAs, KnownProjectGuestCatalog,
    KnownProjectGuestId, KnownProjectGuestSummary, LinkToken, ProjectLink, Purpose,
    ReadingCopyLink, Subject, Through,
};
use guests_messaging::{
    CatalogueGuestInvitationListener, CatalogueGuestListener, CatalogueKnownProjectGuestListener,
    GUEST_CATALOG, GUEST_CATALOG_SHAPE, GUEST_INVITATION_CATALOG, GUEST_INVITATION_CATALOG_SHAPE,
    KNOWN_PROJECT_GUEST_CATALOG, KNOWN_PROJECT_GUEST_CATALOG_SHAPE,
};
use inbox::KeptHandler;
use rebuilds_support::{RebuildRequestDTO, RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transaction, Transactions};

use crate::support::{Guests, IssuingAnswer, NOW, an_invitation, guests, named};

fn an_operator() -> StartedBy {
    StartedBy::Operator {
        account: "account_1".to_owned(),
    }
}

fn the_loom() -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
}

fn known_by_address(name: &str) -> KnownAs {
    KnownAs::Address(EmailAddress::new(&format!("{name}@example.org")).expect("an address"))
}

async fn begun() -> Transaction {
    InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning")
}

/// Ada's link to the loom, listed, and priya, who joined through it with her address, never listed.
async fn priya_joined_unlisted() -> (Guests, GuestInvitationSummary) {
    let guests = guests().await;
    named(&guests.core, "copy_loom", "Chapters 1–3").await;
    let token = guests
        .as_("account_ada")
        .post("/guests/invitations")
        .json(&an_invitation("copy_loom", "Writing group"))
        .await
        .issued()
        .token
        .expect("a link made has a token");
    guests.settle().await;
    guests
        .anyone()
        .post("/guests/join")
        .json(&JoinAsGuestRequest {
            token,
            name: "Priya".to_owned(),
            email: Some("priya@example.org".to_owned()),
            password: None,
            consents: Vec::new(),
            language: None,
        })
        .await
        .assert_status(StatusCode::CREATED);
    let listed = guests
        .invitations
        .invitations_on(None, &the_loom())
        .await
        .expect("listing should succeed")
        .remove(0);

    (guests, listed)
}

async fn rebuild_started(guests: &Guests, list: &str, listener: &str, shape: u32) {
    let mut run = Run::never(list, &[listener], "guests", shape);
    run.start(an_operator(), 0, clock::at(NOW));
    let mut transaction = begun().await;
    assert!(
        guests
            .rebuilds
            .keep(&mut transaction, &run, None)
            .await
            .expect("keeping")
    );
    transaction.finish().await.expect("finishing");
}

async fn standing_of(guests: &Guests, list: &str) -> Standing {
    guests
        .rebuilds
        .run_of(list)
        .await
        .expect("reading")
        .expect("a run")
        .rebuild
        .standing
}

#[tokio::test]
async fn a_rebuild_lists_every_invitation_guest_and_known_guest_and_forgets_what_has_no_stream() {
    // given: ada's link to the loom, and priya, who joined through it, neither she nor her joining listed
    let (guests, listed) = priya_joined_unlisted().await;
    assert_eq!(listed.joined, 0);
    assert!(
        guests
            .who_joined
            .guests_on(&the_loom())
            .await
            .expect("listing should succeed")
            .is_empty()
    );
    // and: an invitation, a guest and a known guest listed that nobody ever recorded
    let stray_invitation = GuestInvitationSummary {
        id: GuestInvitationId::generate(clock::at(NOW)),
        token: LinkToken::kept("stray-token".to_owned()),
        ..listed.clone()
    };
    let stray_guest = GuestSummary {
        id: GuestId::generate(clock::at(NOW)),
        version: Version::of(1),
        invitation: listed.id,
        subject: the_loom(),
        project: ProjectLink::from("project_loom"),
        through: Through::Purpose(Purpose::new("Writing group").expect("a purpose is fine")),
        who: Joiner::Named {
            name: GuestName::new("Lena").expect("a name is fine"),
            email: None,
            access_token: AccessToken::given("stray-access-token").digest(),
        },
        joined_at: clock::at(NOW),
        shut_out_at: None,
        shut_out_settled: false,
    };
    let stray_known = KnownProjectGuestSummary {
        id: KnownProjectGuestId::of(
            &ProjectLink::from("project_loom"),
            &known_by_address("lena"),
        ),
        version: Version::of(1),
        project: ProjectLink::from("project_loom"),
        who: known_by_address("lena"),
        name: Some(GuestName::kept("Lena".to_owned())),
        subjects: vec![the_loom()],
        invited_address: None,
        with_guests: true,
        reachable: true,
        last_contacted_at: clock::at(NOW),
    };
    let mut transaction = begun().await;
    guests
        .invitations
        .remember(&mut transaction, &stray_invitation)
        .await
        .expect("remembering should succeed");
    guests
        .who_joined
        .remember(&mut transaction, &stray_guest)
        .await
        .expect("remembering should succeed");
    guests
        .known
        .remember(&mut transaction, &stray_known)
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for each of the three lists to be rebuilt
    for (list, listener, shape) in [
        (
            GUEST_INVITATION_CATALOG,
            CatalogueGuestInvitationListener::NAME,
            GUEST_INVITATION_CATALOG_SHAPE,
        ),
        (
            GUEST_CATALOG,
            CatalogueGuestListener::NAME,
            GUEST_CATALOG_SHAPE,
        ),
        (
            KNOWN_PROJECT_GUEST_CATALOG,
            CatalogueKnownProjectGuestListener::NAME,
            KNOWN_PROJECT_GUEST_CATALOG_SHAPE,
        ),
    ] {
        rebuild_started(&guests, list, listener, shape).await;
    }

    // when: the chore comes round
    guests.rebuilding.carry_out().await.expect("a round");

    // then: ada's link is listed with priya joined through it, and the stray invitation is not
    let invitations = guests
        .invitations
        .invitations_on(None, &the_loom())
        .await
        .expect("listing should succeed");
    assert_eq!(
        invitations
            .iter()
            .map(|invitation| (invitation.id, invitation.joined))
            .collect::<Vec<_>>(),
        vec![(listed.id, 1)]
    );
    // and: only priya is listed among the guests on the loom
    let on_the_loom = guests
        .who_joined
        .guests_on(&the_loom())
        .await
        .expect("listing should succeed");
    assert_eq!(
        on_the_loom
            .iter()
            .map(|guest| guest.who.name().map(GuestName::as_str))
            .collect::<Vec<_>>(),
        vec![Some("Priya")]
    );
    // and: only priya is known to the loom's project
    assert_eq!(
        guests
            .known
            .ids_after(None, 10)
            .await
            .expect("walking should succeed"),
        vec![KnownProjectGuestId::of(
            &ProjectLink::from("project_loom"),
            &known_by_address("priya")
        )]
    );
    // and: each rebuild is up to date
    for list in [
        GUEST_INVITATION_CATALOG,
        GUEST_CATALOG,
        KNOWN_PROJECT_GUEST_CATALOG,
    ] {
        assert_eq!(
            standing_of(&guests, list).await,
            Standing::UpToDate,
            "{list}"
        );
    }
}

#[tokio::test]
async fn a_rebuild_of_any_of_the_three_lists_asked_for_starts_through_the_one_start_listener() {
    // given: the three lists rebuilt beside the copy of the project names
    let guests = guests().await;

    // when: an operator asks for each of them to be rebuilt
    for list in [
        GUEST_INVITATION_CATALOG,
        GUEST_CATALOG,
        KNOWN_PROJECT_GUEST_CATALOG,
    ] {
        guests
            .listener("start-guest-rebuilds")
            .handle(
                &RebuildRequestDTO {
                    list: list.to_owned(),
                    by: an_operator(),
                    requested_at: clock::at(NOW),
                }
                .message(),
            )
            .await
            .expect("the request is taken");
    }

    // then: the rebuild of each runs
    for list in [
        GUEST_INVITATION_CATALOG,
        GUEST_CATALOG,
        KNOWN_PROJECT_GUEST_CATALOG,
    ] {
        assert_eq!(
            standing_of(&guests, list).await,
            Standing::Running,
            "{list}"
        );
    }
}
