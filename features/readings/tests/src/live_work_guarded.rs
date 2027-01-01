use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use access::{AccessError, HearsAccess, InMemoryAccess, KnownAccess, Role};
use async_trait::async_trait;
use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, Version};
use live::testing::Subscriber;
use serde_json::Value;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::wiring::{Bench, Wired};

const PROJECT: &str = "project_loom";

/// Who may do what, as the feature heard it.
/// It can be made unreachable.
#[derive(Default)]
struct Reachable {
    heard: InMemoryAccess,
    down: AtomicBool,
}

impl Reachable {
    fn reached(&self) -> Result<(), AccessError> {
        if self.down.load(Ordering::SeqCst) {
            return Err(AccessError::Backend("the list is down".into()));
        }

        Ok(())
    }
}

#[async_trait]
impl KnownAccess for Reachable {
    async fn remember_role(
        &self,
        transaction: &mut Transaction,
        project: &str,
        account: &AccountId,
        version: Version,
        role: Option<Role>,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.heard
            .remember_role(transaction, project, account, version, role, at)
            .await
    }

    async fn remember_disbanded(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.heard
            .remember_disbanded(transaction, project, version, at)
            .await
    }

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &str,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), AccessError> {
        self.heard
            .remember_trash(transaction, project, version, in_the_trash)
            .await
    }

    async fn remember_operator(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        operator: bool,
        at: OffsetDateTime,
    ) -> Result<(), AccessError> {
        self.heard
            .remember_operator(transaction, account, version, operator, at)
            .await
    }

    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccessError> {
        self.heard
            .forget_tombstones_laid_before(transaction, before, at_most)
            .await
    }

    async fn role_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Role>, AccessError> {
        self.reached()?;
        self.heard.role_of(within, project, account).await
    }

    async fn membership_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reached()?;
        self.heard
            .membership_version_of(within, project, account)
            .await
    }

    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
    ) -> Result<Option<Version>, AccessError> {
        self.reached()?;
        self.heard
            .leaving_version_of(within, project, account)
            .await
    }

    async fn is_in_the_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reached()?;
        self.heard.is_in_the_trash(within, project).await
    }

    async fn is_heard_of(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
    ) -> Result<bool, AccessError> {
        self.reached()?;
        self.heard.is_heard_of(within, project).await
    }

    async fn projects_of(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reached()?;
        self.heard.projects_of(account).await
    }

    async fn trash_owned_by(&self, account: &AccountId) -> Result<Vec<String>, AccessError> {
        self.reached()?;
        self.heard.trash_owned_by(account).await
    }

    async fn share_a_project(
        &self,
        one: &AccountId,
        other: &AccountId,
    ) -> Result<bool, AccessError> {
        self.reached()?;
        self.heard.share_a_project(one, other).await
    }

    async fn operates(&self, account: &AccountId) -> Result<bool, AccessError> {
        self.reached()?;
        self.heard.operates(account).await
    }

    async fn owners_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reached()?;
        self.heard.owners_of(project).await
    }

    async fn members_of(&self, project: &str) -> Result<Vec<AccountId>, AccessError> {
        self.reached()?;
        self.heard.members_of(project).await
    }
}

struct Guarded {
    access: Arc<Reachable>,
    wired: Wired,
    ada: TestServer,
    grace: TestServer,
}

fn account(named: &str) -> Agent {
    Agent::Account(AccountId::from(named))
}

/// The readings with accounts, where Ada reads the project and nobody else is a member.
async fn a_project_only_ada_may_read() -> Guarded {
    let access = Arc::new(Reachable::default());
    let wired = Bench {
        access: access.clone(),
        with_accounts: true,
        ..Bench::sample(Arc::new(FixedClock::new(clock::at(1_700_000_000))))
    }
    .wired()
    .await;
    wired
        .readings
        .remember_role(
            None,
            PROJECT,
            &AccountId::from("account_ada"),
            Version::of(2),
            Some(Role::Reader),
        )
        .await
        .expect("remembering should succeed");

    Guarded {
        ada: wired.served_as(account("account_ada")),
        grace: wired.served_as(account("account_grace")),
        access,
        wired,
    }
}

#[tokio::test]
async fn whoever_may_read_the_project_follows_its_work() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;
    let server = guarded.wired.socket_as(account("account_ada"));
    let mut ada = Subscriber::on(&server).await;

    // when: ada follows its live work
    ada.subscribe("work", "readings", &[("project", PROJECT)])
        .await;

    // then: she is following it
    ada.following("work").await;
}

#[tokio::test]
async fn whoever_may_not_read_the_project_cannot_follow_its_work_as_if_it_were_not_there() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;
    let server = guarded.wired.socket_as(account("account_grace"));
    let mut grace = Subscriber::on(&server).await;

    // when: grace follows its live work
    grace
        .subscribe("work", "readings", &[("project", PROJECT)])
        .await;

    // then: she is told it is not there
    assert_eq!(grace.ended().await, "not-there");
}

/// Makes a copy of the whole work as an account, and answers its address.
async fn copy_made_by(server: &TestServer, name: &str) -> String {
    let made = server
        .post("/readings/copies")
        .json(&serde_json::json!({
            "project": PROJECT,
            "name": name,
            "shared": { "kind": "work" },
            "open_until": null,
            "deleted_on": null,
        }))
        .await;
    made.assert_status(StatusCode::CREATED);

    format!(
        "/readings/copies/{}",
        made.json::<Value>()["id"]
            .as_str()
            .expect("a copy made has an id")
    )
}

#[tokio::test]
async fn the_copies_of_a_project_are_not_there_for_whoever_may_not_read_it() {
    // given: a project only ada may read, with a copy she made
    let guarded = a_project_only_ada_may_read().await;
    let hers = copy_made_by(&guarded.ada, "Ada's copy").await;

    // when: grace asks for its copies, and for that one
    let listed = guarded
        .grace
        .get(&format!("/readings/copies?project={PROJECT}"))
        .await;
    let one = guarded.grace.get(&hers).await;

    // then: neither is there for her, as if the project were not
    listed.assert_status(StatusCode::NOT_FOUND);
    one.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_copy_is_made_by_any_member_and_by_nobody_else() {
    // given: a project ada may only read
    let guarded = a_project_only_ada_may_read().await;
    let asked = serde_json::json!({
        "project": PROJECT,
        "name": "Ada's copy",
        "shared": { "kind": "work" },
        "open_until": null,
        "deleted_on": null,
    });

    // when: ada, and grace who is not in it, ask to make a copy
    let by_ada = guarded.ada.post("/readings/copies").json(&asked).await;
    let by_grace = guarded.grace.post("/readings/copies").json(&asked).await;

    // then: ada, a reader, makes it, as commenting on the live work makes one
    by_ada.assert_status(StatusCode::CREATED);
    // and: to grace the project is not there
    by_grace.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_copy_is_changed_by_whoever_made_it_or_an_owner_and_by_no_other_member() {
    // given: a project ada may only read, and otto owns
    let guarded = a_project_only_ada_may_read().await;
    guarded
        .wired
        .readings
        .remember_role(
            None,
            PROJECT,
            &AccountId::from("account_otto"),
            Version::of(3),
            Some(Role::Owner),
        )
        .await
        .expect("remembering should succeed");
    let otto = guarded.wired.served_as(account("account_otto"));
    // and: a copy each of them made
    let hers = copy_made_by(&guarded.ada, "Ada's copy").await;
    let ottos = copy_made_by(&otto, "Otto's copy").await;

    // expect: ada is told she may change her own copy and not otto's
    guarded.wired.settle().await;
    let listed: Vec<Value> = guarded
        .ada
        .get(&format!("/readings/copies?project={PROJECT}"))
        .await
        .json();
    let may_change = |name: &str| {
        listed
            .iter()
            .find(|copy| copy["name"] == name)
            .expect("both copies are listed")["may_change"]
            .clone()
    };
    assert_eq!(may_change("Ada's copy"), true);
    assert_eq!(may_change("Otto's copy"), false);
    // and: she renames her own
    guarded
        .ada
        .put(&format!("{hers}/name"))
        .json(&serde_json::json!({ "name": "Mine" }))
        .await
        .assert_status_ok();
    // and: is refused renaming, deleting or extending otto's
    for refused in [
        guarded
            .ada
            .put(&format!("{ottos}/name"))
            .json(&serde_json::json!({ "name": "Not mine" }))
            .await,
        guarded.ada.delete(&ottos).await,
        guarded
            .ada
            .put(&format!("{ottos}/times"))
            .json(&serde_json::json!({ "open_until": null, "deleted_on": null }))
            .await,
    ] {
        refused.assert_status(StatusCode::FORBIDDEN);
        assert_eq!(refused.json::<Value>()["type"], "reading-copy-not-yours");
    }
    // and: otto, an owner, deletes hers
    otto.delete(&hers)
        .await
        .assert_status(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn a_copy_is_read_by_whoever_may_read_the_project_it_was_made_of() {
    // given: a project only ada may read, with a copy she made
    let guarded = a_project_only_ada_may_read().await;
    let hers = copy_made_by(&guarded.ada, "Ada's copy").await;

    // when: ada asks for it by the copy alone
    let one = guarded.ada.get(&hers).await;

    // then: she is given it, the project it was made of found from the copy
    one.assert_status_ok();
    assert_eq!(one.json::<Value>()["contents"]["project"], PROJECT);
}

#[tokio::test]
async fn whoever_may_read_the_project_is_shown_its_work() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;

    // when: ada asks for its live work
    let work = guarded
        .ada
        .get(&format!("/readings/live?project={PROJECT}"))
        .await;

    // then: she is shown it
    work.assert_status_ok();
    assert_eq!(work.json::<Value>()["title"], "The Loom");
}

#[tokio::test]
async fn the_work_of_a_project_is_not_there_for_whoever_may_not_read_it() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;

    // when: grace asks for its live work
    let work = guarded
        .grace
        .get(&format!("/readings/live?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it is not there, as for a project that does not exist
    work.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(work.json::<Value>()["type"], "not-found");
}

#[tokio::test]
async fn a_project_in_the_trash_shows_its_work_to_nobody() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;
    // and: the project put in the trash
    guarded
        .wired
        .readings
        .remember_trash(None, PROJECT, Version::of(3), true)
        .await
        .expect("remembering should succeed");

    // when: ada asks for its live work
    let work = guarded
        .ada
        .get(&format!("/readings/live?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it is not there
    work.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_outline_of_a_project_is_shown_to_whoever_may_read_it_and_not_there_for_anyone_else() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;

    // when: ada and grace ask for its live outline
    let ada = guarded
        .ada
        .get(&format!("/readings/live/outline?project={PROJECT}"))
        .await;
    let grace = guarded
        .grace
        .get(&format!("/readings/live/outline?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: ada is shown it
    ada.assert_status_ok();
    assert_eq!(ada.json::<Value>()[0]["title"], "Morning");
    // and: to grace it is not there, as for a project that does not exist
    grace.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(grace.json::<Value>()["type"], "not-found");
}

#[tokio::test]
async fn a_project_in_the_trash_shows_its_outline_to_nobody() {
    // given: a project only ada may read, put in the trash
    let guarded = a_project_only_ada_may_read().await;
    guarded
        .wired
        .readings
        .remember_trash(None, PROJECT, Version::of(3), true)
        .await
        .expect("remembering should succeed");

    // when: ada asks for its live outline
    let outline = guarded
        .ada
        .get(&format!("/readings/live/outline?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it is not there
    outline.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn whom_to_let_in_not_being_known_is_a_failure_not_a_no() {
    // given: a project only ada may read
    let guarded = a_project_only_ada_may_read().await;
    // and: who may read it cannot be known
    guarded.access.down.store(true, Ordering::SeqCst);

    // when: ada asks for its live work
    let work = guarded
        .ada
        .get(&format!("/readings/live?project={PROJECT}"))
        .expect_failure()
        .await;

    // then: it fails
    work.assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn a_maker_who_left_the_project_may_no_longer_change_their_copy() {
    // given: a project ada may read, with a copy she made
    let guarded = a_project_only_ada_may_read().await;
    let hers = copy_made_by(&guarded.ada, "Ada's copy").await;

    // when: she leaves the project
    guarded
        .wired
        .readings
        .remember_role(
            None,
            PROJECT,
            &AccountId::from("account_ada"),
            Version::of(3),
            None,
        )
        .await
        .expect("remembering should succeed");

    // then: her copy is not there for her, to read or to change
    guarded
        .ada
        .get(&hers)
        .await
        .assert_status(StatusCode::NOT_FOUND);
    guarded
        .ada
        .delete(&hers)
        .await
        .assert_status(StatusCode::NOT_FOUND);
}
