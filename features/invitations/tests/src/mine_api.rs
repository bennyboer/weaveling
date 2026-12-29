use access::HearsAccess;
use acting::Acting;
use axum::Extension;
use axum_test::TestServer;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, Version};
use invitations_contract::InvitationToYouDTO;
use invitations_core::{HearsProjects, Invitation, InvitationCatalog, InvitationId, Person, Role};
use time::Duration;

use crate::wiring;
use crate::wiring::Wired;

const ADA: &str = "ada@example.com";

fn as_account(account: &str, operator: bool) -> Acting {
    Acting {
        agent: Agent::Account(AccountId::from(account)),
        operator,
    }
}

fn grace() -> Acting {
    as_account("account_grace", true)
}

async fn known(wired: &Wired, account: &str, name: &str, email: &str) {
    wired
        .invitations
        .remember_person(
            None,
            &Person {
                account: AccountId::from(account),
                name: name.to_owned(),
                email: EmailAddress::new(email).expect("a plain address"),
            },
        )
        .await
        .expect("remembering should succeed");
}

async fn listed(wired: &Wired, id: InvitationId) -> InvitationId {
    wired
        .invitations
        .catalogue(None, &id)
        .await
        .expect("cataloguing should succeed");

    id
}

async fn a_listed_invitation_into(
    wired: &Wired,
    project: &str,
    role: Role,
    to: &str,
) -> InvitationId {
    let id = wired
        .invitations
        .invite_to_project(&grace(), project, role, to)
        .await
        .expect("an owner may invite")
        .id;

    listed(wired, id).await
}

fn a_moment_later(wired: &Wired, seconds: i64) {
    wired.clock.set(clock::at(1_700_000_000 + seconds));
}

async fn mine(wired: &Wired, acting: Acting) -> Vec<InvitationToYouDTO> {
    let asked = TestServer::new(
        invitations_rest::router(wired.invitations.clone())
            .served_as(acting.agent.clone())
            .layer(Extension(acting)),
    )
    .get("/invitations/mine")
    .await;
    asked.assert_status_ok();

    asked.json()
}

#[tokio::test]
async fn an_account_is_told_the_open_invitations_into_projects_to_its_address_newest_first() {
    // given: ada, grace and a project's name known
    let wired = wiring::a_workbench();
    known(&wired, "account_ada", "Ada Lovelace", ADA).await;
    known(&wired, "account_grace", "Grace Hopper", "grace@example.com").await;
    wired
        .invitations
        .remember_project_name(None, "project_loom", "The Loom", Version::of(1))
        .await
        .expect("remembering should succeed");

    // and: invitations into projects to ada's address however written, newest last
    let ran_out = a_listed_invitation_into(&wired, "project_old", Role::Author, ADA).await;
    a_moment_later(&wired, 120);
    let into_the_loom = a_listed_invitation_into(&wired, "project_loom", Role::Author, ADA).await;
    a_moment_later(&wired, 240);
    let into_the_weft =
        a_listed_invitation_into(&wired, "project_weft", Role::Reader, "  Ada@Example.com ").await;
    a_moment_later(&wired, 360);
    // and: one to another address
    a_listed_invitation_into(&wired, "project_loom", Role::Reader, "hedy@example.com").await;
    // and: one withdrawn
    let withdrawn = a_listed_invitation_into(&wired, "project_shed", Role::Reader, ADA).await;
    wired
        .invitations
        .withdraw(&grace(), &withdrawn, None)
        .await
        .expect("an owner may withdraw");
    listed(&wired, withdrawn).await;
    // and: one to the instance
    a_moment_later(&wired, 480);
    let to_the_instance = wired
        .invitations
        .invite_to_instance(&grace(), ADA)
        .await
        .expect("an operator may invite")
        .id;
    listed(&wired, to_the_instance).await;
    // and: the oldest run out
    let ran_out_until = wired
        .catalog
        .open_to(&EmailAddress::new(ADA).expect("a plain address"))
        .await
        .expect("asking should succeed")
        .into_iter()
        .find(|summary| summary.id == ran_out)
        .expect("listed")
        .until;
    wired.clock.set(ran_out_until + Duration::SECOND);

    // when: ada asks for hers
    let told = mine(&wired, as_account("account_ada", false)).await;

    // then: she is told the open ones into projects newest first, with who invited her and the project's name where known
    let until_of = |seconds: i64| {
        clock::text::serialize(clock::at(1_700_000_000 + seconds) + Invitation::LASTS)
    };
    assert_eq!(
        told,
        vec![
            InvitationToYouDTO {
                id: into_the_weft.to_string(),
                project: "project_weft".to_owned(),
                project_name: None,
                role: "reader".to_owned(),
                invited_by: Some("Grace Hopper".to_owned()),
                until: until_of(240),
            },
            InvitationToYouDTO {
                id: into_the_loom.to_string(),
                project: "project_loom".to_owned(),
                project_name: Some("The Loom".to_owned()),
                role: "author".to_owned(),
                invited_by: Some("Grace Hopper".to_owned()),
                until: until_of(120),
            },
        ],
        "neither the one that ran out, nor another's, nor the one withdrawn, nor the instance's"
    );
}

#[tokio::test]
async fn whoever_invitations_know_nothing_of_or_who_is_no_account_is_told_nothing() {
    // given: an invitation into a project to an address no account is known by
    let wired = wiring::a_workbench();
    a_listed_invitation_into(&wired, "project_loom", Role::Author, ADA).await;

    // then: an account invitations know nothing of is told nothing
    assert!(
        mine(&wired, as_account("account_ada", false))
            .await
            .is_empty()
    );
    // and: whoever is no account is told nothing
    assert!(
        mine(
            &wired,
            Acting {
                agent: Agent::System,
                operator: false,
            }
        )
        .await
        .is_empty()
    );
}

#[tokio::test]
async fn an_invitation_into_a_project_in_the_trash_is_not_told_until_it_is_restored() {
    // given: an invitation into a project to ada
    let wired = wiring::a_workbench();
    known(&wired, "account_ada", "Ada Lovelace", ADA).await;
    let into_the_loom = a_listed_invitation_into(&wired, "project_loom", Role::Author, ADA).await;
    let trash = |version: u64, in_the_trash: bool| {
        let invitations = wired.invitations.clone();
        async move {
            invitations
                .remember_trash(None, "project_loom", Version::of(version), in_the_trash)
                .await
                .expect("remembering should succeed");
        }
    };

    // when: the project is trashed and then restored
    trash(5, true).await;
    let while_trashed = mine(&wired, as_account("account_ada", false)).await;
    trash(6, false).await;
    let restored = mine(&wired, as_account("account_ada", false)).await;

    // then: the invitation is not told while the project is in the trash
    assert!(
        while_trashed.is_empty(),
        "an invitation into a project in the trash waits, as it cannot be taken up"
    );
    // and: it is told once the project is restored
    assert_eq!(
        restored
            .iter()
            .map(|told| told.id.clone())
            .collect::<Vec<_>>(),
        [into_the_loom.to_string()]
    );
}

#[tokio::test]
async fn an_invitation_into_a_project_deleted_is_not_told_before_it_is_withdrawn() {
    // given: invitations to ada into the loom and the shed
    let wired = wiring::a_workbench();
    known(&wired, "account_ada", "Ada Lovelace", ADA).await;
    a_listed_invitation_into(&wired, "project_loom", Role::Author, ADA).await;
    a_moment_later(&wired, 1);
    let into_the_shed = a_listed_invitation_into(&wired, "project_shed", Role::Reader, ADA).await;

    // when: the loom is heard deleted, before its invitations are withdrawn
    wired
        .invitations
        .forget_project(None, "project_loom", time::OffsetDateTime::UNIX_EPOCH)
        .await
        .expect("forgetting should succeed");

    // then: only the shed's invitation is told
    assert_eq!(
        mine(&wired, as_account("account_ada", false))
            .await
            .into_iter()
            .map(|told| told.id)
            .collect::<Vec<_>>(),
        [into_the_shed.to_string()],
        "an invitation into a project that is gone can never be taken up"
    );
}

#[tokio::test]
async fn an_invitation_into_a_project_an_account_blocks_is_not_told_to_it_but_others_are() {
    // given: ada blocking the loom from inviting her, and bo blocking nothing
    let wired = wiring::a_workbench();
    known(&wired, "account_ada", "Ada Lovelace", ADA).await;
    known(&wired, "account_bo", "Bo", "bo@example.com").await;
    wired.blocks_inviting("account_ada", "project_loom").await;

    // when: both are invited into the loom, and ada into the shed as well
    a_listed_invitation_into(&wired, "project_loom", Role::Author, ADA).await;
    let bo_into_the_loom =
        a_listed_invitation_into(&wired, "project_loom", Role::Author, "bo@example.com").await;
    a_moment_later(&wired, 1);
    let ada_into_the_shed =
        a_listed_invitation_into(&wired, "project_shed", Role::Reader, ADA).await;

    // then: ada is told only the shed's invitation
    let told = |invitations: Vec<InvitationToYouDTO>| -> Vec<String> {
        invitations.into_iter().map(|told| told.id).collect()
    };
    assert_eq!(
        told(mine(&wired, as_account("account_ada", false)).await),
        [ada_into_the_shed.to_string()]
    );
    // and: bo is told his into the loom, as the block is ada's alone
    assert_eq!(
        told(mine(&wired, as_account("account_bo", false)).await),
        [bo_into_the_loom.to_string()]
    );
}
