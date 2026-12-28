use access::Role as MemberRole;
use acting::Acting;
use axum::Extension;
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, Version};
use invitations_contract::{
    InvitationPageDTO, InvitationSummaryDTO, InviteRequest, MOST_INVITED_AT_ONCE, ScopeDTO,
    WorkedWithDTO, refused, role,
};
use invitations_core::{HearsProjects, InvitationEvent, InvitationId, KIND, Person};
use serde_json::Value;

use crate::wiring;
use crate::wiring::{ORIGIN as INSTANCE, Wired};

const LOOM: &str = "project_loom";
const MAP: &str = "project_map";
const WEFT: &str = "project_weft";

/// Ada owns the loom and the map; grace and marta work with her in the map, otto in the loom,
/// and priya only in the weft, which ada is no member of.
async fn ada_and_whom_she_works_with() -> Wired {
    let wired = wiring::a_workbench_with_accounts();
    for (project, account, role) in [
        (LOOM, "account_ada", MemberRole::Owner),
        (MAP, "account_ada", MemberRole::Owner),
        (MAP, "account_grace", MemberRole::Author),
        (MAP, "account_marta", MemberRole::Reader),
        (LOOM, "account_otto", MemberRole::Author),
        (WEFT, "account_priya", MemberRole::Owner),
    ] {
        wired.give(project, account, Some(role)).await;
    }
    for (account, name) in [
        ("account_ada", "Ada Lovelace"),
        ("account_grace", "Grace Hopper"),
        ("account_marta", "Marta Grün"),
        ("account_otto", "Otto Gruber"),
        ("account_priya", "Priya Raman"),
    ] {
        wired
            .invitations
            .remember_person(
                None,
                &Person {
                    account: AccountId::from(account),
                    name: name.to_owned(),
                    email: EmailAddress::new(&format!("{}@example.com", &account[8..]))
                        .expect("a plain address"),
                },
            )
            .await
            .expect("remembering should succeed");
    }
    for (project, name) in [(LOOM, "The Loom"), (MAP, "The Map")] {
        wired
            .invitations
            .remember_project_name(None, project, name, Version::of(1))
            .await
            .expect("remembering should succeed");
    }

    wired
}

fn served_to(wired: &Wired, account: &str) -> TestServer {
    let acting = Acting {
        agent: Agent::Account(account.into()),
        operator: false,
    };

    TestServer::new(
        invitations_rest::router(wired.invitations.clone().linking_to(INSTANCE))
            .served_as(acting.agent.clone())
            .layer(Extension(acting)),
    )
}

async fn worked_with(server: &TestServer, project: &str) -> TestResponse {
    server
        .get(&format!("/invitations/worked-with?project={project}"))
        .await
}

fn names(offered: &[WorkedWithDTO]) -> Vec<(&str, Vec<&str>)> {
    offered
        .iter()
        .map(|each| {
            (
                each.name.as_str(),
                each.projects.iter().map(String::as_str).collect(),
            )
        })
        .collect()
}

async fn inviting(server: &TestServer, emails: &[&str], accounts: &[&str]) -> TestResponse {
    server
        .post("/invitations")
        .json(&InviteRequest {
            emails: emails.iter().map(|email| (*email).to_owned()).collect(),
            accounts: accounts
                .iter()
                .map(|account| (*account).to_owned())
                .collect(),
            scope: ScopeDTO::Project {
                project: LOOM.to_owned(),
                role: role::AUTHOR.to_owned(),
            },
        })
        .await
}

/// The invitations made, kept in the list as the list's listener would.
async fn made(wired: &Wired, invited: TestResponse) -> Vec<InvitationSummaryDTO> {
    invited.assert_status(StatusCode::CREATED);
    let made = invited.json::<Vec<InvitationSummaryDTO>>();
    for invitation in &made {
        let id: InvitationId = invitation.id.parse().expect("an invitation's id");
        wired
            .invitations
            .catalogue(None, &id)
            .await
            .expect("cataloguing should succeed");
    }

    made
}

fn refused_as(response: &TestResponse, status: StatusCode, kind: &str) {
    response.assert_status(status);
    assert_eq!(response.json::<Value>()["type"], kind);
}

#[tokio::test]
async fn an_owner_is_offered_whom_she_works_with_elsewhere_by_name_and_the_projects_shared() {
    // given: ada, and whom she works with
    let wired = ada_and_whom_she_works_with().await;

    // when: she asks whom she may pick for the loom
    let offered = worked_with(&served_to(&wired, "account_ada"), LOOM).await;

    // then: grace and marta are offered, with the map they share, by name alone
    offered.assert_status_ok();
    let offered = offered.json::<Vec<WorkedWithDTO>>();
    assert_eq!(
        names(&offered),
        [
            ("Grace Hopper", vec!["The Map"]),
            ("Marta Grün", vec!["The Map"])
        ]
    );
    // and: neither otto, in the loom already, nor priya, whom she shares nothing with, nor ada herself
    assert!(offered.iter().all(|each| {
        !["account_otto", "account_priya", "account_ada"].contains(&each.account.as_str())
    }));
    // and: no address is told
    assert!(
        !serde_json::to_string(&offered)
            .expect("written")
            .contains('@')
    );
}

#[tokio::test]
async fn people_typed_and_picked_are_invited_together_an_account_picked_listed_by_its_name() {
    // given: ada, and whom she works with
    let wired = ada_and_whom_she_works_with().await;
    let ada = served_to(&wired, "account_ada");

    // when: she invites lena's address and picks grace, as authors
    let made = made(
        &wired,
        inviting(&ada, &["lena@example.org"], &["account_grace"]).await,
    )
    .await;

    // then: lena is invited by her address, grace by her name, never her address
    assert_eq!(made.len(), 2);
    assert_eq!(made[0].email.as_deref(), Some("lena@example.org"));
    assert_eq!(made[0].account, None);
    assert_eq!(made[1].email, None);
    assert_eq!(made[1].account.as_deref(), Some("account_grace"));
    assert_eq!(made[1].name.as_deref(), Some("Grace Hopper"));
    // and: the loom's list shows them so
    let listed = ada
        .get(&format!("/invitations?project={LOOM}"))
        .await
        .json::<InvitationPageDTO>();
    let graces = listed
        .invitations
        .iter()
        .find(|listed| listed.account.as_deref() == Some("account_grace"))
        .expect("grace's invitation is listed");
    assert_eq!(
        (graces.email.as_deref(), graces.name.as_deref()),
        (None, Some("Grace Hopper"))
    );
    // and: grace's is issued to the address she is known by, made for her account
    let id: InvitationId = made[1].id.parse().expect("an invitation's id");
    let issued = wired
        .store
        .read_from(None, &AggregateId::from(&id), KIND, Version::of(1))
        .await
        .expect("reading should succeed");
    assert!(matches!(
        &issued[0].event,
        InvitationEvent::Issued { to, for_account: Some(account), .. }
            if to.as_str() == "grace@example.com" && account.as_str() == "account_grace"
    ));
    // and: grace is offered no more, her invitation open
    assert_eq!(
        names(&worked_with(&ada, LOOM).await.json::<Vec<WorkedWithDTO>>()),
        [("Marta Grün", vec!["The Map"])]
    );
}

#[tokio::test]
async fn an_account_whose_address_is_typed_too_is_invited_once_by_that_address() {
    // given: ada, and whom she works with
    let wired = ada_and_whom_she_works_with().await;

    // when: she picks grace and types grace's address too
    let made = made(
        &wired,
        inviting(
            &served_to(&wired, "account_ada"),
            &["grace@example.com"],
            &["account_grace"],
        )
        .await,
    )
    .await;

    // then: grace is invited once, by the address ada knows anyway
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].email.as_deref(), Some("grace@example.com"));
    assert_eq!(made[0].account, None);
}

#[tokio::test]
async fn someone_picked_whom_the_owner_does_not_work_with_is_refused_and_nobody_is_invited() {
    // given: ada, and whom she works with
    let wired = ada_and_whom_she_works_with().await;
    let ada = served_to(&wired, "account_ada");

    // when: she picks priya, whom she shares no project with, beside lena's address
    let invited = inviting(&ada, &["lena@example.org"], &["account_priya"]).await;

    // then: it is not found, and nobody is invited, not even lena
    invited.assert_status(StatusCode::NOT_FOUND);
    assert!(wired.tokens_issued_to("lena@example.org").await.is_empty());
}

#[tokio::test]
async fn nobody_or_too_many_at_once_are_refused() {
    // given: ada, and whom she works with
    let wired = ada_and_whom_she_works_with().await;
    let ada = served_to(&wired, "account_ada");
    let too_many: Vec<String> = (0..=MOST_INVITED_AT_ONCE)
        .map(|n| format!("reader{n}@example.org"))
        .collect();
    let too_many: Vec<&str> = too_many.iter().map(String::as_str).collect();

    // expect: nobody to invite is refused
    refused_as(
        &inviting(&ada, &[], &[]).await,
        StatusCode::BAD_REQUEST,
        refused::NOBODY_INVITED,
    );
    // and: one more than may be invited at once is refused
    refused_as(
        &inviting(&ada, &too_many, &[]).await,
        StatusCode::BAD_REQUEST,
        refused::TOO_MANY_INVITED,
    );
    // and: too many are refused before any of them is read
    refused_as(
        &inviting(&ada, &vec!["no address"; MOST_INVITED_AT_ONCE + 1], &[]).await,
        StatusCode::BAD_REQUEST,
        refused::TOO_MANY_INVITED,
    );
    // and: nobody was invited
    assert!(
        wired
            .tokens_issued_to("reader0@example.org")
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn nobody_is_picked_into_the_instance() {
    // given: ada, an operator here, and whom she works with
    let wired = ada_and_whom_she_works_with().await;
    let acting = Acting {
        agent: Agent::Account("account_ada".into()),
        operator: true,
    };
    let server = TestServer::new(
        invitations_rest::router(wired.invitations.clone().linking_to(INSTANCE))
            .served_as(acting.agent.clone())
            .layer(Extension(acting)),
    );

    // when: she invites lena's address into the instance, picking grace beside it
    let invited = server
        .post("/invitations")
        .json(&InviteRequest {
            emails: vec!["lena@example.org".to_owned()],
            accounts: vec!["account_grace".to_owned()],
            scope: ScopeDTO::Instance,
        })
        .await;

    // then: it is not found, and nobody is invited
    invited.assert_status(StatusCode::NOT_FOUND);
    assert!(wired.tokens_issued_to("lena@example.org").await.is_empty());
}

#[tokio::test]
async fn only_an_owner_is_offered_people_or_invites_them() {
    // given: otto, an author of the loom
    let wired = ada_and_whom_she_works_with().await;
    let otto = served_to(&wired, "account_otto");

    // expect: he is offered nobody, and picks nobody, as no owner
    refused_as(
        &worked_with(&otto, LOOM).await,
        StatusCode::FORBIDDEN,
        refused::NOT_AN_OWNER,
    );
    refused_as(
        &inviting(&otto, &[], &["account_ada"]).await,
        StatusCode::FORBIDDEN,
        refused::NOT_AN_OWNER,
    );
}
