use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use axum::http::header::{COOKIE, SET_COOKIE};
use axum_test::TestServer;
use chores::Chore;
use clock::Clock;
use mailing::{LoggingMailer, Mailer};
use outbox::Cadence;
use serde_json::{Value, json};
use time::OffsetDateTime;
use weaveling_instance::{
    Accounts, Adapters, AssetSettings, InstanceLimits, MailLimit, Mailing, Messages, Relays,
    Secrets, Storage,
};

mod account_deleted;
mod as_guest;
mod guest_feedback_noticed;
mod guest_forgotten;

pub use account_deleted::a_deleted_account_leaves_what_it_gave_naming_nobody_and_nothing_else_of_its_own;
pub use guest_feedback_noticed::feedback_a_guest_gives_is_told_a_member_watching_by_the_bell_and_by_mail_naming_the_guest;
pub use guest_forgotten::a_guest_forgotten_by_their_own_ask_or_by_the_link_in_a_mail_keeps_the_place_of_their_comments_and_not_their_words;

pub const DATABASES: [&str; 19] = [
    "messaging",
    "accounts",
    "invitations",
    "members",
    "notifications",
    "projects",
    "ideas",
    "boards",
    "outline",
    "scenes",
    "appearances",
    "statistics",
    "trash",
    "assets",
    "readings",
    "feedback",
    "refusals",
    "guests",
    "blocks",
];

#[async_trait]
pub trait Backend: Sized + Send + Sync {
    async fn setup() -> Self;

    fn storage(&self) -> Storage;

    /// Where the messages travel. Unless the backend says otherwise, in its databases.
    fn messages(&self) -> Messages {
        Messages::InTheDatabase
    }

    async fn read(&self, database: &str, query: &'static str) -> Vec<String>;

    async fn count(&self, database: &str, query: &'static str) -> i64;

    async fn cleanup(self);
}

pub struct Journey<B: Backend> {
    pub backend: B,
    pub server: TestServer,
    relays: Option<Relays>,
    drop: Option<PathBuf>,
    clock: Arc<Later>,
    chores: Vec<Arc<dyn Chore>>,
}

#[derive(Default)]
struct Later {
    ahead: Mutex<time::Duration>,
}

impl Clock for Later {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc() + *self.ahead.lock().expect("nothing panics holding it")
    }
}

const PURGING_PROJECTS: &str = "purge-the-projects-trash";

const PAST_THE_TRASH: time::Duration = time::Duration::days(31);

pub async fn a_server_on<B: Backend>(backend: &B) -> TestServer {
    TestServer::new(weaveling_instance::app(
        adapters_on(backend, Accounts::Off, Arc::new(Later::default())).await,
    ))
}

async fn adapters_on<B: Backend>(backend: &B, accounts: Accounts, clock: Arc<Later>) -> Adapters {
    adapters_mailing(backend, accounts, Arc::new(LoggingMailer), clock).await
}

/// The adapters on the backend's storage, their messages travelling where the backend says.
async fn adapters_mailing<B: Backend>(
    backend: &B,
    accounts: Accounts,
    mailer: Arc<dyn Mailer>,
    clock: Arc<Later>,
) -> Adapters {
    Adapters::keeping_assets(
        backend.storage(),
        backend.messages().carried(),
        accounts,
        mailer,
        Some("https://weaveling.example.com".to_owned()),
        MailLimit::default(),
        InstanceLimits::default(),
        AssetSettings::default().keeping(accounts),
        Secrets::drawn(),
        clock,
    )
    .await
    .expect("every feature's schema should lay down")
}

/// Serves the adapters and relays what they write, their listeners ready to hear before anything is relayed,
/// as the server starts.
/// Every chore of the service, whatever leases it takes, to be carried out by name.
fn every_chore(adapters: &Adapters) -> Vec<Arc<dyn Chore>> {
    adapters
        .chores()
        .into_iter()
        .flat_map(|leased| leased.chores)
        .collect()
}

async fn served_and_relayed(adapters: Adapters, messages: Messages) -> (TestServer, Relays) {
    let consuming = messages.consuming(&adapters);
    let outboxes = adapters.outboxes();
    let server = TestServer::new(weaveling_instance::app(adapters));
    let consumers = consuming
        .ready()
        .await
        .expect("the listeners should be ready to hear");
    let relays = Relays::started(
        outboxes,
        |stopped| consumers.run(stopped),
        Cadence {
            deliver_every: Duration::from_millis(10),
            ..Cadence::default()
        },
    );

    (server, relays)
}

impl<B: Backend> Journey<B> {
    pub async fn unrelayed() -> Self {
        Self::unrelayed_with(Accounts::Off).await
    }

    pub async fn with_accounts() -> Self {
        Self::unrelayed_with(Accounts::On).await
    }

    async fn unrelayed_with(accounts: Accounts) -> Self {
        let backend = B::setup().await;
        let clock = Arc::new(Later::default());
        let adapters = adapters_on(&backend, accounts, clock.clone()).await;
        let chores = every_chore(&adapters);

        Self {
            backend,
            server: TestServer::new(weaveling_instance::app(adapters)),
            relays: None,
            drop: None,
            clock,
            chores,
        }
    }

    pub async fn relayed() -> Self {
        let backend = B::setup().await;
        let clock = Arc::new(Later::default());
        let adapters = adapters_on(&backend, Accounts::Off, clock.clone()).await;
        let chores = every_chore(&adapters);
        let (server, relays) = served_and_relayed(adapters, backend.messages()).await;

        Self {
            backend,
            server,
            relays: Some(relays),
            drop: None,
            clock,
            chores,
        }
    }

    /// A project started on a relayed server, which then relays no more once the given feature has heard of it,
    /// so what is written in the project next waits to be announced.
    /// Without accounts, a feature lets nothing be done in a project before it has heard it was started.
    pub async fn unrelayed_in_a_project(named: &str, heard_by: &str) -> (Self, String) {
        let mut journey = Self::relayed().await;
        let project = journey.project(named).await;
        assert!(
            until(|| async { journey.backend.count(heard_by, HEARD_OF).await > 0 }).await,
            "{heard_by} should hear the project was started"
        );
        if let Some(relays) = journey.relays.take() {
            relays.stop().await;
        }

        (journey, project)
    }

    pub async fn signed_in(named: &str) -> Self {
        let _ = tracing_subscriber::fmt()
            .with_test_writer()
            .with_env_filter("warn")
            .try_init();
        let backend = B::setup().await;
        let drop = std::env::temp_dir().join(format!(
            "weaveling-journey-{named}-mail-drop-{}",
            std::process::id()
        ));
        let _gone = fs::remove_dir_all(&drop);
        let clock = Arc::new(Later::default());
        let adapters = adapters_mailing(
            &backend,
            Accounts::On,
            Mailing::Dropped { into: drop.clone() }
                .mailer()
                .expect("a drop needs nothing more"),
            clock.clone(),
        )
        .await;
        let chores = every_chore(&adapters);
        let (mut server, relays) = served_and_relayed(adapters, backend.messages()).await;
        server.save_cookies();
        server
            .post("/api/accounts")
            .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
            .await
            .assert_status(StatusCode::ACCEPTED);
        server
            .post("/api/accounts/verification")
            .json(&json!({ "email": "ada@example.com", "code": crate::mail_drop::code_dropped_for(&drop, "ada@example.com") }))
            .await
            .assert_status(StatusCode::NO_CONTENT);
        server
            .post("/api/sessions")
            .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
            .await
            .assert_status_ok();

        Self {
            backend,
            server,
            relays: Some(relays),
            drop: Some(drop),
            clock,
            chores,
        }
    }

    pub async fn deleted_long_ago(&self, path: &str) {
        *self.clock.ahead.lock().expect("nothing panics holding it") = -PAST_THE_TRASH;
        self.delete(path).await;
        *self.clock.ahead.lock().expect("nothing panics holding it") = time::Duration::ZERO;
    }

    pub async fn purge_the_trash(&self) {
        self.carry_out(PURGING_PROJECTS).await;
    }

    /// Carries out the chore of that name once, as its schedule would.
    pub async fn carry_out(&self, named: &str) {
        self.chores
            .iter()
            .find(|chore| chore.named() == named)
            .unwrap_or_else(|| panic!("there should be a chore named {named}"))
            .carry_out()
            .await
            .unwrap_or_else(|why| panic!("{named} should succeed: {why}"));
    }

    pub async fn end(self) {
        if let Some(relays) = self.relays {
            relays.stop().await;
        }
        if let Some(drop) = self.drop {
            let _gone = fs::remove_dir_all(&drop);
        }
        self.backend.cleanup().await;
    }

    /// Posts and expects the given answer.
    /// It retries while a feature has not yet learned who may act in a project.
    /// Each feature learns that a few milliseconds after the members report it.
    pub async fn posted(&self, path: &str, body: Value, answered: StatusCode) -> Value {
        let mut response = self.server.post(path).json(&body).await;
        for _ in 0..1_000 {
            let unheard = matches!(
                response.status_code(),
                StatusCode::NOT_FOUND | StatusCode::FORBIDDEN
            );
            if !unheard || response.status_code() == answered {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
            response = self.server.post(path).json(&body).await;
        }
        response.assert_status(answered);

        response.json()
    }

    pub async fn project(&self, named: &str) -> String {
        id_in(
            &self
                .posted(
                    "/api/projects",
                    json!({ "name": named }),
                    StatusCode::CREATED,
                )
                .await,
            "id",
        )
    }

    pub async fn idea(&self, project: &str, titled: &str) -> String {
        let captured = self
            .posted(
                "/api/ideas",
                json!({ "project": project, "title": titled }),
                StatusCode::CREATED,
            )
            .await;

        id_in(&captured, "id")
    }

    pub async fn scene(&self, project: &str) -> String {
        id_in(
            &self
                .posted(
                    "/api/scenes",
                    json!({ "project": project }),
                    StatusCode::CREATED,
                )
                .await,
            "id",
        )
    }

    pub async fn outline(&self, project: &str) -> String {
        id_in(
            &self
                .posted(
                    "/api/outlines",
                    json!({ "project": project }),
                    StatusCode::OK,
                )
                .await,
            "id",
        )
    }

    pub async fn section(&self, outline: &str, titled: &str) -> String {
        let added = self
            .posted(
                &format!("/api/outlines/{outline}/sections"),
                json!({ "title": titled, "under": null, "after": null }),
                StatusCode::CREATED,
            )
            .await;

        id_in(&added, "section")
    }

    pub async fn attach(&self, outline: &str, kind: &str, id: &str, section: &str) {
        self.posted(
            &format!("/api/outlines/{outline}/attachments"),
            json!({ "attachment": { "kind": kind, "id": id }, "section": section, "after": null }),
            StatusCode::OK,
        )
        .await;
    }

    pub async fn signed_in_as_another(&self, email: &str) {
        let drop = self
            .drop
            .as_ref()
            .expect("only a journey signed in has a mail drop");
        self.server
            .post("/api/accounts")
            .json(
                &json!({ "email": email, "name": "Another", "password": "another long password" }),
            )
            .await
            .assert_status(StatusCode::ACCEPTED);
        self.server
            .post("/api/accounts/verification")
            .json(
                &json!({ "email": email, "code": crate::mail_drop::code_dropped_for(drop, email) }),
            )
            .await
            .assert_status(StatusCode::NO_CONTENT);
        self.server
            .post("/api/sessions")
            .json(&json!({ "email": email, "password": "another long password" }))
            .await
            .assert_status_ok();
    }

    pub async fn link(&self, scene: &str, idea: &str) {
        self.posted(
            &format!("/api/scenes/{scene}/ideas"),
            json!({ "idea": idea }),
            StatusCode::OK,
        )
        .await;
    }

    pub async fn delete(&self, path: &str) {
        self.server
            .delete(path)
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }

    /// Deletes an idea, which puts it into the trash, and purges it from there at once.
    pub async fn discard_idea(&self, idea: &str) {
        self.delete(&format!("/api/ideas/{idea}")).await;
        self.server
            .post(&format!("/api/ideas/{idea}/purge"))
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }

    /// Deletes a scene, which puts it into the trash, and purges it from there at once.
    pub async fn discard_scene(&self, scene: &str) {
        self.delete(&format!("/api/scenes/{scene}")).await;
        self.server
            .post(&format!("/api/scenes/{scene}/purge"))
            .await
            .assert_status(StatusCode::NO_CONTENT);
    }

    /// A reading copy of the whole of a project, open and kept without end.
    pub async fn reading_copy(&self, project: &str) -> String {
        id_in(
            &self
                .posted(
                    "/api/readings/copies",
                    json!({
                        "project": project,
                        "name": "For Lena",
                        "shared": { "kind": "book" },
                        "open_until": null,
                        "deleted_on": null,
                    }),
                    StatusCode::CREATED,
                )
                .await,
            "id",
        )
    }

    /// A draft on the whole of a reading copy, begun once the feedback has heard of the copy, as it does a moment after it is made.
    pub async fn drafted_in(&self, copy: &str, saying: &str) -> String {
        let draft = json!({
            "about": { "kind": "reading_copy", "reading_copy": copy, "place": { "kind": "whole" } },
            "comment": [{ "kind": "paragraph", "runs": [{ "kind": "text", "text": saying }] }],
        });
        self.heard_by_the_feedback(copy).await;

        id_in(
            &self
                .posted("/api/feedback", draft, StatusCode::CREATED)
                .await,
            "id",
        )
    }

    /// Waits until the feedback heard of the copy, as a draft begun before is kept pending and passed over when submitted.
    pub async fn heard_by_the_feedback(&self, copy: &str) {
        let heard = crate::journeys::a_query_of(format!(
            "SELECT count(*) FROM known_reading_copies \
             WHERE copy = '{copy}' AND open_version IS NOT NULL"
        ));
        assert!(
            until(|| async { self.backend.count("feedback", heard).await == 1 }).await,
            "the feedback should hear of the copy"
        );
    }

    /// Submits the drafts named together, as the client does: by their ids.
    pub async fn submitted(&self, drafts: &[&str]) {
        self.server
            .post("/api/feedback/submitted")
            .json(&json!({ "drafts": drafts }))
            .await
            .assert_status_ok();
    }

    pub async fn read(&self, path: &str) -> Value {
        self.server.get(path).await.json()
    }
}

pub fn id_in(answer: &Value, key: &str) -> String {
    answer[key]
        .as_str()
        .unwrap_or_else(|| panic!("the answer should carry its {key}"))
        .to_owned()
}

/// A query written for one journey's values, kept for the rest of the run as the backends take only static queries.
pub fn a_query_of(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

pub async fn until<F, Fut>(settled: F) -> bool
where
    F: Fn() -> Fut,
    Fut: Future<Output = bool>,
{
    for _ in 0..1_000 {
        if settled().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    false
}

const WAITING: &str = "SELECT routing_key FROM outbox WHERE published_at IS NULL ORDER BY entry";
const HEARD_OF: &str = "SELECT count(*) FROM access_trash";
const RELAYED: &str =
    "SELECT routing_key FROM outbox WHERE published_at IS NOT NULL ORDER BY entry";

pub async fn a_project_is_read_back_and_left_waiting_to_be_announced<B: Backend>() {
    // given: a server with no relay running
    let journey = Journey::<B>::unrelayed().await;

    // when: a project is started
    let id = journey.project("The Weaver's Apprentice").await;

    // then: it is read back
    assert_eq!(
        journey.read(&format!("/api/projects/{id}")).await["name"],
        "The Weaver's Apprentice",
        "reading an aggregate replays its stream, so this needs no projection"
    );
    // and: its start waits to be announced
    assert_eq!(
        journey.backend.read("projects", WAITING).await,
        ["project.started"],
        "the store enqueues and a relay publishes, and with no relay running the message waits here"
    );
    journey.end().await;
}

pub async fn a_captured_idea_is_read_back_and_left_waiting_to_be_announced<B: Backend>() {
    // given: a project on a server with no relay running any more
    let (journey, project) = Journey::<B>::unrelayed_in_a_project("Capturing", "ideas").await;

    // when: an idea is captured in it
    let id = journey.idea(&project, "A girl in a wood").await;

    // then: it is read back
    assert_eq!(
        journey.read(&format!("/api/ideas/{id}")).await["title"],
        "A girl in a wood",
        "reading an aggregate replays its stream, so this needs no projection"
    );
    // and: its capture waits to be announced
    assert_eq!(
        journey.backend.read("ideas", WAITING).await,
        ["idea.captured"]
    );
    journey.end().await;
}

pub async fn what_was_written_survives_a_second_api_built_on_the_same_databases<B: Backend>() {
    // given: a project written through one server
    let backend = B::setup().await;
    let first = a_server_on(&backend).await;
    let id = id_in(
        &first
            .post("/api/projects")
            .json(&json!({ "name": "Outliving" }))
            .await
            .json(),
        "id",
    );
    drop(first);

    // when: a second server is built on the same databases
    let second = a_server_on(&backend).await;

    // then: it reads the project back
    assert_eq!(
        second
            .get(&format!("/api/projects/{id}"))
            .await
            .json::<Value>()["name"],
        "Outliving",
        "an in-memory store would have forgotten this the moment the first server went away"
    );
    backend.cleanup().await;
}

pub async fn every_feature_keeps_its_rows_where_it_was_told_to<B: Backend>() {
    // given: a project
    let (journey, project) = Journey::<B>::unrelayed_in_a_project("Apart", "ideas").await;

    // when: an idea is captured in it
    journey.idea(&project, "A girl in a wood").await;

    // then: the projects and the ideas have written their rows
    for (feature, counting) in [
        ("projects", "SELECT count(*) FROM events"),
        ("projects", "SELECT count(*) FROM outbox"),
        ("ideas", "SELECT count(*) FROM events"),
        ("ideas", "SELECT count(*) FROM outbox"),
    ] {
        let held = journey.backend.count(feature, counting).await;
        assert!(held > 0, "{feature} should have written: {counting}");
    }
    // and: the boards have written none
    assert_eq!(
        journey
            .backend
            .count("boards", "SELECT count(*) FROM events")
            .await,
        0,
        "capturing an idea must not write into another feature's database"
    );
    journey.end().await;
}

pub async fn a_relay_carries_what_was_captured_all_the_way_to_its_catalog<B: Backend>() {
    // given: a project on a relayed server
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Relaying").await;

    // when: an idea is captured in it
    journey.idea(&project, "A girl in a wood").await;

    // then: it reaches the catalog of ideas
    assert!(
        until(|| async {
            journey.read(&format!("/api/ideas?project={project}")).await["ideas"][0]["title"]
                == "A girl in a wood"
        })
        .await,
        "the catalog is a projection, so this is the whole chain: append, outbox, relay, listener"
    );
    // and: the project reaches the list of projects
    assert!(
        until(|| async {
            let projects = journey.read("/api/projects").await;
            projects.as_array().is_some_and(|all| {
                all.iter()
                    .any(|listed| listed["id"] == project.as_str() && listed["name"] == "Relaying")
            })
        })
        .await,
        "projects travel the same chain as everything else, each on its own database"
    );
    journey.end().await;
}

pub async fn deleting_a_project_sweeps_away_everything_it_held<B: Backend>() {
    // given: a project holding an idea, a scene, a board and an outline
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Doomed").await;
    journey.idea(&project, "A girl in a wood").await;
    let scene = journey.scene(&project).await;
    journey
        .posted("/api/boards", json!({ "project": project }), StatusCode::OK)
        .await;
    journey.outline(&project).await;
    let ideas = format!("/api/ideas?project={project}");
    assert!(
        until(|| async {
            journey.read(&ideas).await["ideas"]
                .as_array()
                .is_some_and(|ideas| !ideas.is_empty())
        })
        .await,
        "the idea has to be catalogued before deleting can be shown to sweep it away"
    );

    // when: it is deleted long ago and the trash purged
    journey
        .deleted_long_ago(&format!("/api/projects/{project}"))
        .await;
    journey.purge_the_trash().await;

    // then: its ideas are gone, as the project is no more to list them in
    assert!(
        until(|| async {
            journey
                .backend
                .count("ideas", "SELECT count(*) FROM idea_summaries")
                .await
                == 0
        })
        .await,
        "a deleted project must not leave its ideas behind; with a durable store an orphan \
         outlives the session rather than dying with the process"
    );
    // and: its board and outline
    assert!(
        until(|| async {
            journey
                .backend
                .count("boards", "SELECT count(*) FROM board_summaries")
                .await
                == 0
                && journey
                    .backend
                    .count("outline", "SELECT count(*) FROM outline_summaries")
                    .await
                    == 0
        })
        .await,
        "the board and the outline go with the project, each disposing its own"
    );
    // and: its scene
    assert!(
        until(|| async {
            journey
                .server
                .get(&format!("/api/scenes/{scene}"))
                .await
                .status_code()
                == StatusCode::NOT_FOUND
        })
        .await,
        "the CRDT store holds the only copy of the prose, and nothing points at this scene \
         but its own project column, so the project's sweep is the only thing that can reach it"
    );
    // and: nothing was given up on the way
    let stuck = journey
        .backend
        .read("refusals", "SELECT listener || ': ' || why FROM refusals")
        .await;
    assert!(
        stuck.is_empty(),
        "a cascade that gives up has half finished, which is worse than not starting: {stuck:?}"
    );
    journey.end().await;
}

pub async fn discarding_an_idea_unlinks_it_from_every_scene<B: Backend>() {
    // given: an idea linked to a scene
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Linking").await;
    let idea = journey.idea(&project, "A girl in a wood").await;
    let scene = journey.scene(&project).await;
    journey.link(&scene, &idea).await;

    // when: the idea is deleted and purged from the trash
    journey.discard_idea(&idea).await;

    // then: the scene no longer links it
    assert!(
        until(|| async {
            journey.read(&format!("/api/scenes/{scene}")).await["ideas"]
                .as_array()
                .is_some_and(Vec::is_empty)
        })
        .await,
        "the scene owns the link, so only a scenes listener hearing the discard can drop it"
    );
    journey.end().await;
}

pub async fn purging_a_scene_takes_it_out_of_the_book<B: Backend>() {
    // given: a scene placed in an outline
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Unplacing").await;
    let outline = journey.outline(&project).await;
    let section = journey.section(&outline, "Part One").await;
    let scene = journey.scene(&project).await;
    journey.attach(&outline, "scene", &scene, &section).await;

    // when: the scene is deleted and purged from the trash
    journey.discard_scene(&scene).await;

    // then: the outline no longer holds it
    assert!(
        until(|| async {
            journey.read(&format!("/api/outlines/{outline}")).await["sections"][0]["attachments"]
                .as_array()
                .is_some_and(Vec::is_empty)
        })
        .await,
        "the outline owns the placement, so only an outline listener hearing the deletion can let go"
    );
    journey.end().await;
}

pub async fn a_project_trash_lists_what_was_deleted_until_it_is_restored_or_purged<B: Backend>() {
    // given: ada's project with an idea and a scene
    let journey = Journey::<B>::signed_in("trash-list").await;
    let project = journey.project("Trashing").await;
    let idea = journey.idea(&project, "The loom").await;
    let scene = journey.scene(&project).await;
    let ada = journey
        .read(&format!("/api/members?project={project}"))
        .await[0]["account"]
        .clone();
    let listed = || async {
        journey
            .read(&format!("/api/trash?project={project}"))
            .await
            .as_array()
            .cloned()
            .unwrap_or_default()
    };

    // when: both are deleted
    journey.delete(&format!("/api/ideas/{idea}")).await;
    journey.delete(&format!("/api/scenes/{scene}")).await;

    // then: the trash lists both, the scene deleted last first, each deleted by ada
    assert!(
        until(|| async { listed().await.len() == 2 }).await,
        "the trash feature hears both features' trashings"
    );
    let trash = listed().await;
    assert_eq!(
        (trash[0]["kind"].clone(), trash[0]["id"].clone()),
        (json!("scene"), json!(scene))
    );
    assert_eq!(
        (trash[1]["kind"].clone(), trash[1]["title"].clone()),
        (json!("idea"), json!("The loom"))
    );
    assert!(trash.iter().all(|thing| thing["deleted_by"] == ada));

    // when: the idea is restored and the scene purged
    journey
        .server
        .post(&format!("/api/ideas/{idea}/restore"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    journey
        .server
        .post(&format!("/api/scenes/{scene}/purge"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the trash is empty
    assert!(
        until(|| async { listed().await.is_empty() }).await,
        "a restoring and a purge each take a thing off the list"
    );
    journey.end().await;
}

pub async fn a_book_is_read_as_its_project_and_its_outline_tell_it<B: Backend>() {
    // given: a project written in German, with an outline
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("The Loom").await;
    journey
        .server
        .put(&format!("/api/projects/{project}/details"))
        .json(&json!({ "language": "de", "description": "" }))
        .await
        .assert_status_success();
    let outline = journey.outline(&project).await;

    // when: a chapter is added, and a part under it
    let chapter = journey.section(&outline, "Morning").await;
    let part = id_in(
        &journey
            .posted(
                &format!("/api/outlines/{outline}/sections"),
                json!({ "title": "The market", "under": chapter, "after": null }),
                StatusCode::CREATED,
            )
            .await,
        "section",
    );

    // then: the book is titled by the project, in the language its details name, and laid out as the outline is
    let book = format!("/api/readings/live?project={project}");
    let expected = json!({
        "project": project,
        "title": "The Loom",
        "language": "de",
        "parts": [
            { "kind": "section", "section": chapter, "depth": 0, "title": "Morning" },
            { "kind": "section", "section": part, "depth": 1, "title": "The market" },
        ],
    });
    assert!(
        until(|| async { journey.read(&book).await == expected }).await,
        "the readings keep their own book, from the project's name and details and the outline's state, on {:?}",
        journey.read(&book).await
    );
    journey.end().await;
}

pub async fn linking_an_idea_is_announced_and_relayed<B: Backend>() {
    // given: a scene
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Announcing").await;
    let scene = journey.scene(&project).await;

    // when: an idea is linked to it
    journey.link(&scene, "idea_1").await;

    // then: the linking is relayed after the scene's creation
    assert!(
        until(|| async {
            journey.backend.read("scenes", RELAYED).await == ["scene.created", "scene.idea-linked"]
        })
        .await,
        "the link is written and announced in one transaction, and the scenes outbox is relayed like every other"
    );
    journey.end().await;
}

pub async fn an_idea_appears_wherever_it_was_noted_or_linked_until_discarded<B: Backend>() {
    // given: an idea noted in an outline
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Appearing").await;
    let idea = journey.idea(&project, "A girl in a wood").await;
    let outline = journey.outline(&project).await;
    let section = journey.section(&outline, "Chapter one").await;
    journey.attach(&outline, "idea", &idea, &section).await;
    // and: a scene
    let scene = journey.scene(&project).await;

    // when: the idea is linked to the scene
    journey.link(&scene, &idea).await;

    // then: it appears in both
    let appearances = format!("/api/appearances?idea={idea}");
    assert!(
        until(|| async {
            let mut places: Vec<Value> =
                serde_json::from_value(journey.read(&appearances).await).unwrap_or_default();
            places.sort_by_key(|place| place["type"].to_string());

            places
                == [
                    json!({ "type": "scene", "id": scene }),
                    json!({ "type": "section", "id": section }),
                ]
        })
        .await,
        "appearances hear both the outline and scenes, each through its own outbox"
    );

    // when: the idea is deleted and purged from the trash
    journey.discard_idea(&idea).await;

    // then: it appears nowhere
    assert!(
        until(|| async {
            journey
                .read(&appearances)
                .await
                .as_array()
                .is_some_and(Vec::is_empty)
        })
        .await,
        "a discarded idea appears nowhere, however many places it was in"
    );
    journey.end().await;
}

pub async fn whoever_starts_a_project_owns_it<B: Backend>() {
    // given: a signed in author
    let journey = Journey::<B>::signed_in("owning").await;

    // when: she starts a project
    let project = journey.project("Owned").await;

    // then: she is its owner
    let owned = vec![format!("{project} owner")];
    let (backend, owned) = (&journey.backend, &owned);
    assert!(
        until(|| async move {
            backend
                .read("members", "SELECT project || ' ' || role FROM memberships")
                .await
                == *owned
        })
        .await,
        "the start is relayed, the members are founded by its listener, and the list hears of them"
    );
    journey.end().await;
}

pub async fn the_appearances_of_an_idea_are_there_only_for_whoever_may_read_its_project<
    B: Backend,
>() {
    // given: a project its owner may read
    let journey = Journey::<B>::signed_in("appearing").await;
    let project = journey.project("Appearing").await;
    let server = &journey.server;
    let at = format!("/api/projects/{project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may read the project once the members have heard of her"
    );
    // and: an idea and a scene in it
    let idea = journey.idea(&project, "A girl in a wood").await;
    let scene = journey.scene(&project).await;

    // when: the idea is linked to the scene
    journey.link(&scene, &idea).await;

    // then: its owner reads where it appears
    let asked = format!("/api/appearances?idea={idea}");
    let placed = json!([{ "type": "scene", "id": scene }]);
    let (asked, placed) = (&asked, &placed);
    assert!(
        until(|| async move { server.get(asked).await.json::<Value>() == *placed }).await,
        "the link is relayed with its project, and the appearances keep both"
    );
    // when: another account signs in
    journey.signed_in_as_another("grace@example.com").await;
    // then: its appearances are not found
    server.get(asked).await.assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn the_board_of_a_project_is_there_only_for_whoever_may_read_its_project<B: Backend>() {
    // given: a project its owner may read
    let journey = Journey::<B>::signed_in("pinning").await;
    let project = journey.project("Pinned").await;
    let server = &journey.server;
    let at = format!("/api/projects/{project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may read the project once the members have heard of her"
    );
    // and: its board
    let opened = journey
        .posted("/api/boards", json!({ "project": project }), StatusCode::OK)
        .await;
    let board = opened["id"].as_str().expect("a board has an id").to_owned();

    // when: another account signs in
    journey.signed_in_as_another("grace@example.com").await;

    // then: it neither opens nor reads the board
    server
        .post("/api/boards")
        .json(&json!({ "project": project }))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    server
        .get(&format!("/api/boards/{board}"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn the_outline_of_a_project_is_there_only_for_whoever_may_read_its_project<B: Backend>() {
    // given: a project its owner may read
    let journey = Journey::<B>::signed_in("outlining").await;
    let project = journey.project("Outlined").await;
    let server = &journey.server;
    let at = format!("/api/projects/{project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may read the project once the members have heard of her"
    );
    // and: its outline
    let outline = journey.outline(&project).await;

    // when: another account signs in
    journey.signed_in_as_another("grace@example.com").await;

    // then: it neither opens nor reads the outline
    server
        .post("/api/outlines")
        .json(&json!({ "project": project }))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    server
        .get(&format!("/api/outlines/{outline}"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn the_scenes_of_a_project_are_there_only_for_whoever_may_read_its_project<B: Backend>() {
    // given: a project its owner may read
    let journey = Journey::<B>::signed_in("writing").await;
    let project = journey.project("Written").await;
    let server = &journey.server;
    let at = format!("/api/projects/{project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may read the project once the members have heard of her"
    );
    // and: a scene in it
    let scene = journey.scene(&project).await;

    // when: another account signs in
    journey.signed_in_as_another("grace@example.com").await;

    // then: it neither lists nor reads the scenes
    for path in [
        format!("/api/scenes?project={project}"),
        format!("/api/scenes/{scene}"),
    ] {
        server.get(&path).await.assert_status(StatusCode::NOT_FOUND);
    }
    // and: it starts none
    server
        .post("/api/scenes")
        .json(&json!({ "project": project }))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn the_members_of_a_project_are_listed_for_whoever_may_read_it<B: Backend>() {
    // given: a project its owner may list the members of
    let journey = Journey::<B>::signed_in("members").await;
    let project = journey.project("Shared").await;
    let server = &journey.server;
    let at = format!("/api/members?project={project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may list the members once they have heard of her"
    );

    // when: she lists them
    let listed: Value = server.get(&at).await.json();
    // then: she alone is listed, as owner
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["role"], "owner");

    // when: another account signs in
    journey.signed_in_as_another("grace@example.com").await;

    // then: the members are not found
    server.get(&at).await.assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn an_account_invited_into_a_project_joins_it_by_taking_the_invitation_up<B: Backend>() {
    // given: a project its owner may invite into
    let journey = Journey::<B>::signed_in("joining").await;
    let project = journey.project("Shared").await;
    let server = &journey.server;
    let at = format!("/api/members?project={project}");
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    // and: an account invited into it as author
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;
    // and: the link mailed to it
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let token = crate::mail_drop::invitation_token_mailed_to(drop, "grace@example.com")
        .await
        .expect("the link should have been mailed");
    // and: the invited account signed in
    journey.signed_in_as_another("grace@example.com").await;

    // when: it takes the invitation up
    assert!(
        until(|| async {
            server
                .post("/api/accounts/current/invitations/accept")
                .json(&json!({ "token": token }))
                .await
                .status_code()
                == StatusCode::NO_CONTENT
        })
        .await,
        "accounts hear of the invitation only through the outbox, its relay and their own listener"
    );
    // then: it joins as an author
    assert!(
        until(|| async {
            let listed: Value = server.get(&at).await.json();
            listed
                .as_array()
                .is_some_and(|members| members.iter().any(|member| member["role"] == "author"))
        })
        .await,
        "invitations accept what accounts took up, and members let her join as she was invited"
    );
    // and: the members are listed by name, once the members heard both sign-ups, without addresses
    assert!(
        until(|| async {
            let listed: Value = server.get(&at).await.json();
            listed
                .as_array()
                .is_some_and(|members| members.iter().all(|member| member["name"].is_string()))
        })
        .await,
        "members hear each sign-up by a listener of their own, which may trail the one letting her join"
    );
    let listed: Value = server.get(&at).await.json();
    assert_eq!(
        listed,
        json!([
            { "account": listed[0]["account"], "role": "owner", "name": "Ada" },
            { "account": listed[1]["account"], "role": "author", "name": "Another" },
        ]),
        "members heard both sign-ups, so she sees whom she writes with by name, but no address"
    );
    journey.end().await;
}

pub async fn the_owner_of_a_deleted_project_neither_lists_its_members_nor_invites_into_it<
    B: Backend,
>() {
    // given: a project its owner may list the members of
    let journey = Journey::<B>::signed_in("disbanding").await;
    let project = journey.project("Gone").await;
    let server = &journey.server;
    let at = format!("/api/members?project={project}");
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::OK }).await,
        "its owner may list the members once they have heard of her"
    );
    // and: the projects heard she owns it, so she may delete it
    let owned = crate::journeys::a_query_of(format!(
        "SELECT count(*) FROM access_roles WHERE project = '{project}'"
    ));
    assert!(
        until(|| async { journey.backend.count("projects", owned).await == 1 }).await,
        "the projects hear of her apart from the members"
    );

    // when: it is deleted long ago and the trash purged
    journey
        .deleted_long_ago(&format!("/api/projects/{project}"))
        .await;
    journey.purge_the_trash().await;

    // then: nobody may invite into it
    assert!(
        until(|| async {
            server
                .post("/api/invitations")
                .json(&json!({
                    "emails": ["grace@example.com"],
                    "scope": { "kind": "project", "project": project, "role": "author" },
                }))
                .await
                .status_code()
                == StatusCode::NOT_FOUND
        })
        .await,
        "the members hear the project deleted and let everyone go, so nobody invites into it"
    );
    // and: its members are not found, once the members have heard it deleted too
    assert!(
        until(|| async { server.get(&at).await.status_code() == StatusCode::NOT_FOUND }).await,
        "the invitations may hear the deletion before the members do"
    );
    journey.end().await;
}

pub async fn an_account_is_told_in_the_application_what_it_is_invited_into_and_joins_there<
    B: Backend,
>() {
    // given: a project its owner may invite into
    let journey = Journey::<B>::signed_in("told").await;
    let project = journey.project("Shared").await;
    let server = &journey.server;
    let members = format!("/api/members?project={project}");
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    // and: an account invited into it as author
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;

    // when: the invited account signs in
    journey.signed_in_as_another("grace@example.com").await;

    // then: it is told what it is invited into and by whom
    assert!(
        until(|| async {
            let mine: Value = server.get("/api/invitations/mine").await.json();
            mine[0]["project_name"] == "Shared" && mine[0]["invited_by"] == "Ada"
        })
        .await,
        "invitations hear of her sign-up, the project's name and who invited, all through the outbox"
    );
    let mine: Value = server.get("/api/invitations/mine").await.json();
    assert_eq!(mine.as_array().map(Vec::len), Some(1));
    assert_eq!(mine[0]["project"], project);
    assert_eq!(mine[0]["role"], "author");

    // when: it takes the invitation up there
    assert!(
        until(|| async {
            server
                .post(&format!(
                    "/api/accounts/current/invitations/{}/accept",
                    mine[0]["id"].as_str().unwrap_or_default()
                ))
                .await
                .status_code()
                == StatusCode::NO_CONTENT
        })
        .await,
        "taken up once the accounts have kept the invitation's ticket, which they do on a listener of their own, so the list may show it a moment before"
    );

    // then: it joins as it was invited
    assert!(
        until(|| async {
            let listed: Value = server.get(&members).await.json();
            listed
                .as_array()
                .is_some_and(|members| members.iter().any(|member| member["role"] == "author"))
        })
        .await,
        "taken up in the application, no link followed, she joins as she was invited"
    );
    // and: it is invited to it no more
    assert!(
        until(|| async {
            server
                .get("/api/invitations/mine")
                .await
                .json::<Value>()
                .as_array()
                .is_some_and(Vec::is_empty)
        })
        .await,
        "and is invited to it no more"
    );
    journey.end().await;
}

pub async fn an_owner_picks_someone_she_works_with_into_another_project_who_joins_there<
    B: Backend,
>() {
    // given: grace, invited by her address into ada's map, and joined it
    let journey = Journey::<B>::signed_in("picked").await;
    let map = journey.project("Map").await;
    let server = &journey.server;
    let inviting = |project: &str| format!("/api/invitations?project={project}");
    let map_inviting = inviting(&map);
    assert!(
        until(|| async { server.get(&map_inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": map, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;
    journey.signed_in_as_another("grace@example.com").await;
    crate::journeys::accepted_in_the_application(server, "Map").await;
    let as_ada = || async {
        server
            .post("/api/sessions")
            .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
            .await
            .assert_status_ok();
    };

    // when: ada starts the loom and asks whom she may pick for it
    as_ada().await;
    let loom = journey.project("Loom").await;
    let offered_for_loom = format!("/api/invitations/worked-with?project={loom}");
    let mut offered = Value::Null;
    for _ in 0..1_000 {
        offered = server.get(&offered_for_loom).await.json::<Value>();
        if offered[0]["name"] == "Another" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // then: grace is offered, by her name and the map they share, never her address
    assert_eq!(
        offered[0]["name"], "Another",
        "invitations hears she joined the map"
    );
    assert_eq!(offered[0]["projects"], json!(["Map"]));
    assert!(!offered.to_string().contains('@'));

    // when: ada picks her into the loom as a reader
    let picked = server
        .post("/api/invitations")
        .json(&json!({
            "accounts": [offered[0]["account"]],
            "scope": { "kind": "project", "project": loom, "role": "reader" },
        }))
        .await;

    // then: grace is invited by her name, her address untold
    picked.assert_status(StatusCode::CREATED);
    let made = picked.json::<Value>();
    assert_eq!(
        (&made[0]["name"], &made[0]["email"]),
        (&json!("Another"), &Value::Null)
    );

    // when: grace signs in and takes it up where she is told of it
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();
    crate::journeys::accepted_in_the_application(server, "Loom").await;

    // then: she reads the loom as she was invited
    let members = format!("/api/members?project={loom}");
    assert!(
        until(|| async {
            let listed: Value = server.get(&members).await.json();
            listed
                .as_array()
                .is_some_and(|members| members.iter().any(|member| member["role"] == "reader"))
        })
        .await,
        "picked by her name, she joins as she was invited"
    );
    journey.end().await;
}

/// Takes up, in the application, the invitation into the project of that name, once it is told there.
async fn accepted_in_the_application(server: &TestServer, project_name: &str) {
    let mut mine = Value::Null;
    for _ in 0..1_000 {
        mine = server.get("/api/invitations/mine").await.json::<Value>();
        if mine[0]["project_name"] == project_name {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        mine[0]["project_name"], project_name,
        "invitations hear of the invitation, the account and the project's name"
    );
    let accept = format!(
        "/api/accounts/current/invitations/{}/accept",
        mine[0]["id"].as_str().unwrap_or_default()
    );
    assert!(
        until(|| async { server.post(&accept).await.status_code() == StatusCode::NO_CONTENT })
            .await,
        "taken up once the accounts have kept the invitation's ticket"
    );
}

pub async fn an_account_turns_down_in_the_application_what_it_is_invited_into<B: Backend>() {
    // given: a project its owner may invite into
    let journey = Journey::<B>::signed_in("turned-down").await;
    let project = journey.project("Shared").await;
    let server = &journey.server;
    let members = format!("/api/members?project={project}");
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    // and: an account invited into it as author
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;

    // and: the invited account signed in and told of it
    journey.signed_in_as_another("grace@example.com").await;
    assert!(
        until(|| async {
            server
                .get("/api/invitations/mine")
                .await
                .json::<Value>()
                .as_array()
                .is_some_and(|mine| mine.len() == 1)
        })
        .await,
        "invitations hear of her sign-up"
    );
    // when: it turns the invitation down there
    let mine: Value = server.get("/api/invitations/mine").await.json();
    assert!(
        until(|| async {
            server
                .post(&format!(
                    "/api/accounts/current/invitations/{}/decline",
                    mine[0]["id"].as_str().unwrap_or_default()
                ))
                .await
                .status_code()
                == StatusCode::NO_CONTENT
        })
        .await,
        "turned down once the accounts have kept the invitation's ticket, which they do on a listener of their own, so the list may show it a moment before"
    );

    // then: it is invited to it no more
    assert!(
        until(|| async {
            server
                .get("/api/invitations/mine")
                .await
                .json::<Value>()
                .as_array()
                .is_some_and(Vec::is_empty)
        })
        .await,
        "turned down, she is invited to it no more"
    );
    // and: the owner sees it turned down
    server
        .post("/api/sessions")
        .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
        .await
        .assert_status_ok();
    let invited = format!("/api/invitations?project={project}");
    let listed: Value = server.get(&invited).await.json();
    assert_eq!(listed["invitations"][0]["email"], "grace@example.com");
    assert_eq!(listed["invitations"][0]["status"], "declined");
    assert_eq!(
        listed["invitations"][0]["declined_for"], "turned-down",
        "the owner sees why"
    );
    // and: nobody joined
    assert!(
        !server
            .get(&members)
            .await
            .json::<Value>()
            .as_array()
            .is_some_and(|members| members.iter().any(|member| member["role"] == "author")),
        "and nobody joined"
    );
    journey.end().await;
}

pub async fn an_account_signed_out_turns_down_by_the_link_what_it_is_invited_into<B: Backend>() {
    // given: a project its owner may invite into
    let journey = Journey::<B>::signed_in("turned-down-by-link").await;
    let project = journey.project("Shared").await;
    let server = &journey.server;
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    // and: an account for the address to invite
    journey.signed_in_as_another("grace@example.com").await;
    server
        .post("/api/sessions")
        .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
        .await
        .assert_status_ok();
    // and: an invitation mailed to that address
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;
    let token = crate::mail_drop::invitation_token_mailed_to(
        journey
            .drop
            .as_ref()
            .expect("a journey signed in has a mail drop"),
        "grace@example.com",
    )
    .await
    .expect("the link should have been mailed");
    // and: its link refusing a sign-up for an address that has an account
    let signing_up = || async {
        server
            .post("/api/accounts/by-invitation")
            .do_not_save_cookies()
            .json(&json!({ "token": token, "name": "Grace", "password": "another long password" }))
            .await
            .json::<Value>()["type"]
            .clone()
    };
    assert!(
        until(|| async { signing_up().await == "email-address-has-account" }).await,
        "accounts keep the ticket, though her address has an account already"
    );
    // and: the invitations listing it, where its link is looked up
    assert!(
        until(|| async {
            let listed: Value = server.get(&inviting).await.json();
            listed["invitations"][0]["email"] == "grace@example.com"
        })
        .await,
        "the invitations list what they issued once they hear it"
    );

    // when: it is turned down by the link
    server
        .post("/api/invitations/decline")
        .json(&json!({ "token": token }))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the link signs nobody up
    assert!(
        until(|| async { signing_up().await == "invitation-invalid" }).await,
        "accounts hear it was turned down and forget the ticket, so the link signs nobody up after"
    );
    // and: the owner sees it turned down
    let invited = format!("/api/invitations?project={project}");
    assert!(
        until(|| async {
            let listed: Value = server.get(&invited).await.json();
            listed["invitations"][0]["declined_for"] == "turned-down"
        })
        .await,
        "and the owner sees it turned down"
    );
    journey.end().await;
}

pub async fn without_accounts_nothing_is_written_in_a_project_never_started_or_in_the_trash<
    B: Backend,
>() {
    // given: a project started on a server without accounts, its outline opened once heard of
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Standing").await;
    journey.outline(&project).await;

    // when: a project never started is written in
    let never = "project_031VkO0hnpeQZUiAB7nDma";
    for (path, body) in [
        ("/api/outlines", json!({ "project": never })),
        ("/api/boards", json!({ "project": never })),
        ("/api/scenes", json!({ "project": never })),
        ("/api/ideas", json!({ "project": never, "title": "Lost" })),
    ] {
        // then: each feature refuses it, rather than starting something there
        journey
            .server
            .post(path)
            .json(&body)
            .await
            .assert_status(StatusCode::NOT_FOUND);
    }

    // when: the project is put in the trash
    journey.delete(&format!("/api/projects/{project}")).await;

    // then: its outline is refused once the outline has heard it
    assert!(
        until(|| async {
            journey
                .server
                .post("/api/outlines")
                .json(&json!({ "project": project }))
                .await
                .status_code()
                == StatusCode::NOT_FOUND
        })
        .await,
        "a project in the trash may only be restored, with accounts or without"
    );
    journey.end().await;
}

pub async fn a_draft_in_a_reading_copy_is_kept_in_the_feedback_database_and_erased_once_deleted<
    B: Backend,
>() {
    // given: a reading copy of a project on a relayed server
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Kept feedback").await;
    let copy = journey.reading_copy(&project).await;

    // when: a draft is begun in it
    let piece = journey.drafted_in(&copy, "Lovely.").await;

    // then: the feedback database keeps the piece, once its catalog heard of it, and its event
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM feedback")
                .await
                == 1
        })
        .await,
        "the catalog should hear of the draft"
    );
    assert_eq!(
        journey
            .backend
            .count("feedback", "SELECT count(*) FROM events")
            .await,
        1
    );
    // and: it is listed as the draft it is
    assert_eq!(
        journey
            .read(&format!(
                "/api/feedback/drafts?subjects=reading_copy:{copy}"
            ))
            .await[0]["comment"][0]["runs"][0]["text"],
        "Lovely."
    );

    // when: the draft is deleted
    journey
        .server
        .delete(&format!("/api/feedback/{piece}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the feedback database keeps no word of it, only the snapshot that it was deleted, once its catalog heard
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM feedback")
                .await
                == 0
        })
        .await,
        "the catalog should hear the draft was deleted"
    );
    assert_eq!(
        journey
            .backend
            .count("feedback", "SELECT count(*) FROM events")
            .await,
        1
    );
    assert_eq!(
        journey
            .backend
            .count(
                "feedback",
                "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%Lovely%'"
            )
            .await,
        0,
        "a deleted piece's words are erased from its history"
    );
    journey.end().await;
}

pub async fn a_deleted_reading_copy_takes_its_feedback_with_it<B: Backend>() {
    // given: a reading copy with feedback given in it and a draft
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Swept feedback").await;
    let copy = journey.reading_copy(&project).await;
    let lovely = journey.drafted_in(&copy, "Lovely.").await;
    journey.submitted(&[&lovely]).await;
    journey.drafted_in(&copy, "Still thinking.").await;

    // when: the copy is deleted
    journey
        .server
        .delete(&format!("/api/readings/copies/{copy}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: its feedback is swept, drafts and all, and no word of it is kept
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM feedback")
                .await
                == 0
        })
        .await,
        "the copy's deletion should reach the feedback, which sweeps what was given in it"
    );
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "feedback",
                    "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%Lovely%' OR CAST(body AS TEXT) LIKE '%thinking%'"
                )
                .await
                == 0
        })
        .await,
        "the words of a deleted copy's feedback are erased with it, a draft heard of only once its copy was gone erased by a follow-up"
    );
    journey.end().await;
}

pub async fn a_deleted_project_takes_the_feedback_in_its_copies_with_it<B: Backend>() {
    // given: a project with feedback given in a reading copy of it and a draft
    let journey = Journey::<B>::relayed().await;
    let project = journey.project("Doomed feedback").await;
    let copy = journey.reading_copy(&project).await;
    let lovely = journey.drafted_in(&copy, "Lovely.").await;
    journey.submitted(&[&lovely]).await;
    journey.drafted_in(&copy, "Still thinking.").await;

    // when: the project is deleted long ago and the trash purged
    journey
        .deleted_long_ago(&format!("/api/projects/{project}"))
        .await;
    journey.purge_the_trash().await;

    // then: the readings delete its copy, and the feedback sweeps what was given in it, drafts and all
    assert!(
        until(|| async {
            journey
                .backend
                .count("feedback", "SELECT count(*) FROM feedback")
                .await
                == 0
        })
        .await,
        "the project's deletion should reach the readings, whose copy's deletion reaches the feedback"
    );
    // and: no word of it is kept
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "feedback",
                    "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%Lovely%' OR CAST(body AS TEXT) LIKE '%thinking%'"
                )
                .await
                == 0
        })
        .await,
        "the words of a deleted project's feedback are erased with it, a draft heard of only once its copy was gone erased by a follow-up"
    );
    journey.end().await;
}

pub async fn a_guest_joins_through_an_invitation_kept_in_the_guests_database<B: Backend>() {
    // given: a signed in owner's project and a reading copy of it
    let journey = Journey::<B>::signed_in("inviting").await;
    let project = journey.project("Shared by link").await;
    let copy = journey.reading_copy(&project).await;

    // when: she invites guests to the copy, once the guests heard of it and of her role
    let asked = json!({
        "subject": format!("reading_copy:{copy}"),
        "for": "anyone",
        "purpose": "Beta readers",
        "at_most": 5,
        "password": "weft",
    });
    let mut issued = None;
    for _ in 0..1_000 {
        let response = journey
            .server
            .post("/api/guests/invitations")
            .json(&asked)
            .await;
        if response.status_code() == StatusCode::CREATED {
            issued = Some(response.json::<Value>()[0]["invitation"].clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let issued = issued.expect("the guests should hear of the copy and of her role, and issue it");

    // then: the guests database keeps it once its list heard of it, the password only as a digest
    assert!(
        until(|| async {
            journey
                .backend
                .count("guests", "SELECT count(*) FROM guest_invitations")
                .await
                == 1
        })
        .await,
        "the list should hear of the invitation"
    );
    assert_eq!(
        journey
            .backend
            .count(
                "guests",
                "SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%\"weft\"%'"
            )
            .await,
        0,
        "the password is kept only as a digest"
    );
    // and: it is listed on the copy as issued
    let listed = journey
        .read(&format!(
            "/api/guests/invitations?subject=reading_copy:{copy}"
        ))
        .await;
    assert_eq!(listed[0]["id"], issued["id"]);
    assert_eq!(listed[0]["purpose"], "Beta readers");
    assert_eq!(listed[0]["asks_password"], true);

    // when: someone signed out follows its link
    let token = issued["token"].as_str().expect("a link made has a token");
    let mut invited = Value::Null;
    for _ in 0..1_000 {
        invited = journey
            .server
            .post("/api/guests/invited-to")
            .json(&json!({ "token": token }))
            .clear_cookies()
            .await
            .json::<Value>();
        if invited["shared_by"].is_string() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // then: they are told who shares what, once the guests heard her name, and that it asks a password
    assert_eq!(
        invited,
        json!({
            "kind": "open",
            "shared_by": "Ada",
            "subject_name": "For Lena",
            "asks_password": true,
            "for_account": false,
        })
    );

    // when: priya joins through it as a guest, with the password
    let joined = journey
        .server
        .post("/api/guests/join")
        .clear_cookies()
        .json(&json!({ "token": token, "name": "Priya", "password": "weft" }))
        .await;

    // then: she is told her own link, which the guests database keeps only as a digest
    joined.assert_status(StatusCode::CREATED);
    // and: she joined as herself, the invitation counting her and her own joining both done as the guest
    assert_eq!(
        journey
            .backend
            .count(
                "guests",
                "SELECT count(*) FROM events WHERE agent LIKE 'guest:guest_%' AND name IN ('GUEST_JOINED', 'JOINED')"
            )
            .await,
        2,
        "a guest joining acts as themselves"
    );
    // and: a session is begun for her, kept by its digest
    assert_eq!(
        journey
            .backend
            .count("guests", "SELECT count(*) FROM guest_sessions")
            .await,
        1,
        "joining begins a session"
    );
    let own = joined.json::<Value>()["personal_link"]
        .as_str()
        .expect("a guest is told their own link")
        .to_owned();
    assert_eq!(
        journey
            .backend
            .count(
                "guests",
                Box::leak(
                    format!("SELECT count(*) FROM events WHERE CAST(body AS TEXT) LIKE '%{own}%'")
                        .into_boxed_str()
                )
            )
            .await,
        0,
        "a guest's own link is kept only as a digest"
    );
    // and: the link counts her, once its list heard of it
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "guests",
                    "SELECT count(*) FROM guest_invitations WHERE joined = 1",
                )
                .await
                == 1
        })
        .await,
        "the list should count who joined"
    );
    // and: she is listed among the guests who joined, to be found when she comes back
    assert!(
        until(|| async {
            journey
                .backend
                .count("guests", "SELECT count(*) FROM guests")
                .await
                == 1
        })
        .await,
        "the list of guests should hear she joined"
    );

    // when: she reads the copy she joined, through her session alone
    let session = joined
        .headers()
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|set| set.to_str().ok())
        .find(|set| set.starts_with("__Host-weaveling_guest="))
        .and_then(|set| set.split(';').next())
        .expect("joining begins a session held in a cookie")
        .to_owned();
    let as_priya = || async {
        journey
            .server
            .get(&format!("/api/readings/copies/{copy}"))
            .clear_cookies()
            .add_header(COOKIE, session.as_str())
            .await
    };

    // then: it is there for her, once the readings heard she joined
    assert!(
        until(|| async { as_priya().await.status_code() == StatusCode::OK }).await,
        "the readings should hear she joined, and let her read the copy"
    );
    assert_eq!(
        as_priya().await.json::<Value>()["copy"]["may_change"],
        false
    );
    // and: nothing a guest may not call lets her through, deleting the copy or listing the project's copies
    for refused in [
        journey
            .server
            .delete(&format!("/api/readings/copies/{copy}"))
            .clear_cookies()
            .add_header(COOKIE, session.as_str())
            .await,
        journey
            .server
            .get(&format!("/api/readings/copies?project={project}"))
            .clear_cookies()
            .add_header(COOKIE, session.as_str())
            .await,
    ] {
        refused.assert_status(StatusCode::UNAUTHORIZED);
    }
    journey.end().await;
}

pub async fn an_account_keeps_a_project_from_inviting_it_and_allows_it_again<B: Backend>() {
    // given: a project ada started
    let journey = Journey::<B>::signed_in("blocking").await;
    let project = journey.project("Kept Out").await;
    let server = &journey.server;
    // and: grace signed in
    journey.signed_in_as_another("grace@example.com").await;
    let asked = json!({ "subject": { "kind": "project", "id": project }, "from": "inviting" });

    // when: she keeps the project from inviting her, once the blocks have heard of it
    let made = journey
        .posted("/api/blocks", asked.clone(), StatusCode::CREATED)
        .await;

    // then: it is listed by the project's name
    let listed = server.get("/api/blocks").await.json::<Value>();
    assert_eq!(
        listed["blocks"],
        json!([{
            "id": made["id"],
            "subject": { "kind": "project", "id": project, "name": "Kept Out" },
            "from": "inviting",
        }])
    );
    // and: blocking it again finds the block there
    let again = journey.posted("/api/blocks", asked, StatusCode::OK).await;
    assert_eq!(again["id"], made["id"]);
    // and: the block is kept in the blocks' own database
    assert_eq!(
        journey
            .backend
            .count("blocks", "SELECT count(*) FROM events")
            .await,
        1
    );

    // when: she allows the project again
    let block = made["id"].as_str().expect("a block has an id");
    server
        .delete(&format!("/api/blocks/{block}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: nothing is listed
    assert_eq!(
        server.get("/api/blocks").await.json::<Value>()["blocks"],
        json!([])
    );
    journey.end().await;
}

pub async fn a_project_an_account_blocks_invites_it_unseen_until_it_is_allowed_again<B: Backend>() {
    // given: a project ada started, and grace blocking it from inviting her
    let journey = Journey::<B>::signed_in("blocked-inviting").await;
    let project = journey.project("Kept Out").await;
    let server = &journey.server;
    journey.signed_in_as_another("grace@example.com").await;
    let block = journey
        .posted(
            "/api/blocks",
            json!({ "subject": { "kind": "project", "id": project }, "from": "inviting" }),
            StatusCode::CREATED,
        )
        .await;
    // and: notifications and invitations keeping it, each in its own database
    for kept in ["notifications", "invitations"] {
        assert!(
            until(|| async {
                journey
                    .backend
                    .count(kept, "SELECT count(*) FROM kept_blocks")
                    .await
                    == 1
            })
            .await,
            "{kept} hears of the block through the outbox"
        );
    }

    // when: ada invites grace into it
    let as_ada = || async {
        server
            .post("/api/sessions")
            .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
            .await
            .assert_status_ok();
    };
    as_ada().await;
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["grace@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;

    // then: ada is told it was not delivered to grace's address, as for any address not reached
    assert!(
        until(|| async {
            let noticed: Value = server
                .get("/api/notifications?channel=bell")
                .await
                .json::<Value>()["notices"]
                .clone();
            noticed.as_array().is_some_and(|notices| {
                notices.iter().any(|notice| {
                    notice["about"]["kind"] == "not-delivered"
                        && notice["about"]["to"] == "grace@example.com"
                        && notice["about"]["about"]["kind"] == "invited"
                })
            })
        })
        .await,
        "notifications tells the inviter instead"
    );
    // and: the invitation is listed for ada as any other
    let invited = format!("/api/invitations?project={project}");
    assert!(
        until(|| async {
            server.get(&invited).await.json::<Value>()["invitations"][0]["email"]
                == "grace@example.com"
        })
        .await,
        "the invitation is issued and listed"
    );

    // when: grace looks
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();

    // then: she is neither told of it nor sees it among her invitations
    let noticed: Value = server
        .get("/api/notifications?channel=bell")
        .await
        .json::<Value>()["notices"]
        .clone();
    assert!(
        noticed.as_array().is_some_and(|notices| notices
            .iter()
            .all(|notice| notice["about"]["kind"] != "invited")),
        "nothing is noted for her"
    );
    assert_eq!(
        server.get("/api/invitations/mine").await.json::<Value>(),
        json!([]),
        "invitations leaves it out of her list"
    );

    // when: she allows the project again
    let block = block["id"].as_str().expect("a block has an id");
    server
        .delete(&format!("/api/blocks/{block}"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the invitation still open shows among hers
    assert!(
        until(|| async {
            let mine: Value = server.get("/api/invitations/mine").await.json();
            mine[0]["project"] == project.as_str()
        })
        .await,
        "invitations hears of the lift and lists it again"
    );
    journey.end().await;
}

pub async fn a_known_account_picked_is_told_by_a_notice_and_joins_through_it_as_itself<
    B: Backend,
>() {
    // given: ada's project with two reading copies, a link to the first for anyone
    let journey = Journey::<B>::signed_in("known-account").await;
    let server = &journey.server;
    let project = journey.project("Known").await;
    let first = journey.reading_copy(&project).await;
    let second = journey.reading_copy(&project).await;
    let asked = json!({
        "subject": format!("reading_copy:{first}"),
        "for": "anyone",
        "purpose": "Beta readers",
    });
    let mut issued = None;
    for _ in 0..1_000 {
        let response = server.post("/api/guests/invitations").json(&asked).await;
        if response.status_code() == StatusCode::CREATED {
            issued = Some(response.json::<Value>()[0]["invitation"].clone());
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let issued = issued.expect("the guests should hear of the copy and of her role, and issue it");
    let token = issued["token"].as_str().expect("a link made has a token");
    // and: grace, who joined the first as herself
    journey.signed_in_as_another("grace@example.com").await;
    crate::journeys::joined_as_herself(server, token).await;

    // when: ada picks grace among the known guests of the second copy
    server
        .post("/api/sessions")
        .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
        .await
        .assert_status_ok();
    let around = format!("/api/guests/known?subject=reading_copy:{second}");
    let mut known = Value::Null;
    for _ in 0..1_000 {
        known = server.get(&around).await.json::<Value>();
        if known[0]["with_account"] == true && known[0]["name"] == "Another" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        (&known[0]["with_account"], &known[0]["name"]),
        (&json!(true), &json!("Another")),
        "the guests learn that grace joined as herself, and her account's name"
    );
    let picked = server
        .post("/api/guests/invitations")
        .json(&json!({
            "subject": format!("reading_copy:{second}"),
            "for": "people",
            "emails": [],
            "known": [known[0]["id"]],
        }))
        .await;

    // then: the link is made for her account, shown by her name
    picked.assert_status(StatusCode::CREATED);
    let made = picked.json::<Value>()[0]["invitation"].clone();
    assert_eq!(
        (&made["for"], &made["name"]),
        (&json!("account"), &json!("Another"))
    );

    // when: grace looks at her notifications
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();
    let mut shared = Value::Null;
    for _ in 0..1_000 {
        let noticed: Value = server
            .get("/api/notifications?channel=bell")
            .await
            .json::<Value>()["notices"]
            .clone();
        if let Some(found) = noticed.as_array().and_then(|notices| {
            notices
                .iter()
                .find(|notice| notice["about"]["kind"] == "shared-with-you")
        }) {
            shared = found.clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        !shared.is_null(),
        "notifications hears of the invitation made for her account and tells her by the bell"
    );
    let link = shared["about"]["token"]
        .as_str()
        .expect("the notice leads to the link")
        .to_owned();

    // then: its link is told her as made for her account, once the guests list it
    assert!(
        until(|| async {
            server
                .post("/api/guests/invited-to")
                .json(&json!({ "token": link }))
                .await
                .json::<Value>()["for_account"]
                == true
        })
        .await,
        "the guests list the link, which the notice may outrun"
    );
    // and: through it she joins the second copy as herself
    crate::journeys::joined_as_herself(server, &link).await;
    journey.end().await;
}

/// Joins through the link as the account signed in, once the guests list the link, which trails its making.
async fn joined_as_herself(server: &TestServer, token: &str) {
    let mut joined = StatusCode::NOT_FOUND;
    for _ in 0..1_000 {
        joined = server
            .post("/api/guests/join/as-account")
            .json(&json!({ "token": token }))
            .await
            .status_code();
        if joined != StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(joined, StatusCode::CREATED, "she joins as herself");
}

/// A project ada started, its reading copy shared with lena's address,
/// and lena asking from the forget link in that mail that the project not invite her again.
async fn a_project_blocked_by_the_forget_link<B: Backend>(
    journey: &Journey<B>,
    named: &str,
) -> String {
    let project = journey.project(named).await;
    let copy = journey.reading_copy(&project).await;
    let server = &journey.server;
    crate::journeys::invited_into(journey, &copy, "lena@example.com").await;
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let token = crate::journeys::forget_token_mailed_to(drop, "lena@example.com")
        .await
        .expect("the share should have been mailed with a link to forget");

    server
        .post("/api/guests/forget")
        .json(&serde_json::json!({ "token": token, "block": true }))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NO_CONTENT);

    project
}

pub async fn an_address_blocking_a_project_is_not_invited_and_finds_the_block_once_it_signs_up<
    B: Backend,
>() {
    // given: a reading copy of a project ada started, shared with lena's address
    let journey = Journey::<B>::signed_in("address-blocked").await;
    let server = &journey.server;

    // when: lena follows the forget link in its mail, asking the project not to invite her again
    let project =
        crate::journeys::a_project_blocked_by_the_forget_link(&journey, "Kept Out By Address")
            .await;

    // then: the block is kept by her address's digest alone, by the blocks and by notifications
    for (kept, counted) in [
        (
            "blocks",
            "SELECT count(*) FROM blocks WHERE blocker_kind = 'address'",
        ),
        ("notifications", "SELECT count(*) FROM kept_blocks"),
    ] {
        assert!(
            until(|| async { journey.backend.count(kept, counted).await == 1 }).await,
            "{kept} hears of the block"
        );
    }
    assert!(
        journey
            .backend
            .read("blocks", "SELECT blocker FROM blocks")
            .await
            .iter()
            .all(|blocker| !blocker.contains('@')),
        "the address itself is never kept"
    );

    // when: ada invites her address into the project
    let inviting = format!("/api/invitations?project={project}");
    assert!(
        until(|| async { server.get(&inviting).await.status_code() == StatusCode::OK }).await,
        "its owner may invite once the invitations have heard of her"
    );
    journey
        .posted(
            "/api/invitations",
            json!({
                "emails": ["lena@example.com"],
                "scope": { "kind": "project", "project": project, "role": "author" },
            }),
            StatusCode::CREATED,
        )
        .await;

    // then: ada is told it was not delivered to lena's address
    assert!(
        until(|| async {
            let noticed: Value = server
                .get("/api/notifications?channel=bell")
                .await
                .json::<Value>()["notices"]
                .clone();
            noticed.as_array().is_some_and(|notices| {
                notices.iter().any(|notice| {
                    notice["about"]["kind"] == "not-delivered"
                        && notice["about"]["to"] == "lena@example.com"
                        && notice["about"]["about"]["kind"] == "invited"
                })
            })
        })
        .await,
        "notifications tells the inviter instead"
    );

    // when: lena signs up with that address
    journey.signed_in_as_another("lena@example.com").await;

    // then: she finds the project among her blocks
    assert!(
        until(|| async {
            let blocks: Value = server.get("/api/blocks").await.json();
            blocks["blocks"][0]["subject"]["id"] == project.as_str()
        })
        .await,
        "the address's block becomes her account's"
    );
    // and: the block is kept by her address no more
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "blocks",
                    "SELECT count(*) FROM blocks WHERE blocker_kind = 'address'",
                )
                .await
                == 0
        })
        .await,
        "the address's block is forgotten once it is the account's"
    );
    // and: the invitation is not among hers
    assert!(
        until(|| async {
            journey
                .backend
                .count("invitations", "SELECT count(*) FROM kept_blocks")
                .await
                == 1
        })
        .await,
        "invitations hears of her account's block"
    );
    assert_eq!(
        server.get("/api/invitations/mine").await.json::<Value>(),
        json!([]),
        "invitations leaves it out of her list"
    );
    journey.end().await;
}

/// The token of the link to forget, in a mail that shared something with the address.
async fn forget_token_mailed_to(drop: &Path, address: &str) -> Option<String> {
    crate::journeys::link_mailed_to(drop, address, "/guest/forget#").await
}

/// The token of the link leading past `leading` in a mail sent to the address, once it is there.
async fn link_mailed_to(drop: &Path, address: &str, leading: &str) -> Option<String> {
    for _ in 0..3_000 {
        if let Some(token) = crate::journeys::link_dropped_for(drop, address, leading) {
            return Some(token);
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    None
}

fn link_dropped_for(drop: &Path, address: &str, leading: &str) -> Option<String> {
    fs::read_dir(drop)
        .expect("the drop should have been made")
        .map(|entry| {
            serde_json::from_slice::<Value>(
                &fs::read(entry.expect("an entry").path()).expect("readable"),
            )
            .expect("a mail as JSON")
        })
        .filter(|mail| mail["to"] == address)
        .find_map(|mail| {
            mail["body"].as_str().and_then(|body| {
                body.split_once(leading).map(|(_, rest)| {
                    rest.split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                })
            })
        })
}

pub async fn an_address_allows_a_project_again_through_a_link_mailed_to_it<B: Backend>() {
    // given: lena's address blocking a project ada started, from the forget link
    let journey = Journey::<B>::signed_in("address-allows-again").await;
    let server = &journey.server;
    let project =
        crate::journeys::a_project_blocked_by_the_forget_link(&journey, "Allowed Again").await;
    let active = "SELECT count(*) FROM kept_blocks WHERE active";
    assert!(
        until(|| async { journey.backend.count("notifications", active).await == 1 }).await,
        "notifications hears of the block"
    );

    // when: someone signed out asks for a link to what her address blocks
    server
        .post("/api/blocks/address/link")
        .clear_cookies()
        .json(&json!({ "email": "lena@example.com", "language": "en" }))
        .await
        .assert_status(StatusCode::ACCEPTED);

    // then: a link is mailed to her address, leading to the project blocked
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let token = crate::journeys::link_mailed_to(drop, "lena@example.com", "/blocked/address#")
        .await
        .expect("the link should have been mailed");
    let listed: Value = server
        .get(&format!("/api/blocks/address?token={token}"))
        .clear_cookies()
        .await
        .json();
    assert_eq!(listed["blocks"][0]["subject"]["id"], project.as_str());

    // when: she allows the project again through it
    let block = listed["blocks"][0]["id"]
        .as_str()
        .expect("a block has an id");
    server
        .delete(&format!("/api/blocks/address/{block}?token={token}"))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the link lists nothing any more
    let listed: Value = server
        .get(&format!("/api/blocks/address?token={token}"))
        .clear_cookies()
        .await
        .json();
    assert_eq!(listed["blocks"], json!([]));
    // and: notifications lets the project reach her address again
    assert!(
        until(|| async { journey.backend.count("notifications", active).await == 0 }).await,
        "notifications hears the block lifted"
    );
    // and: a link cut short leads nowhere
    server
        .get(&format!(
            "/api/blocks/address?token={}",
            &token[..token.len() - 2]
        ))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NOT_FOUND);
    journey.end().await;
}

pub async fn an_account_blocking_by_the_forget_link_finds_the_block_with_its_account<B: Backend>() {
    // given: grace with an account, and a reading copy of ada's project shared with grace's address
    let journey = Journey::<B>::signed_in("account-blocks-by-link").await;
    let server = &journey.server;
    journey.signed_in_as_another("grace@example.com").await;
    server
        .post("/api/sessions")
        .json(&json!({ "email": "ada@example.com", "password": "correct horse battery" }))
        .await
        .assert_status_ok();
    let project = journey.project("Kept Out By Grace").await;
    let copy = journey.reading_copy(&project).await;
    crate::journeys::invited_into(&journey, &copy, "grace@example.com").await;
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let token = crate::journeys::forget_token_mailed_to(drop, "grace@example.com")
        .await
        .expect("the share should have been mailed with a link to forget");

    // when: she follows it signed out, asking the project not to invite her again
    server
        .post("/api/guests/forget")
        .json(&serde_json::json!({ "token": token, "block": true }))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: the block is her account's, never her address's
    assert!(
        until(|| async {
            journey
                .backend
                .count(
                    "blocks",
                    "SELECT count(*) FROM blocks WHERE blocker_kind = 'account'",
                )
                .await
                == 1
        })
        .await,
        "the blocks feature blocks the project for her account"
    );
    assert_eq!(
        journey
            .backend
            .count(
                "blocks",
                "SELECT count(*) FROM blocks WHERE blocker_kind = 'address'",
            )
            .await,
        0
    );
    // and: she finds it where her account finds its blocks
    server
        .post("/api/sessions")
        .json(&json!({ "email": "grace@example.com", "password": "another long password" }))
        .await
        .assert_status_ok();
    let hers: Value = server.get("/api/blocks").await.json();
    assert_eq!(hers["blocks"][0]["subject"]["id"], project.as_str());
    journey.end().await;
}

/// How many mails were dropped for the address so far.
fn mails_dropped_for(drop: &Path, address: &str) -> usize {
    fs::read_dir(drop)
        .expect("the drop should have been made")
        .filter(|entry| {
            let mail: Value = serde_json::from_slice(
                &fs::read(entry.as_ref().expect("an entry").path()).expect("readable"),
            )
            .expect("a mail as JSON");
            mail["to"] == address
        })
        .count()
}

/// The address invited into a copy just made: at once, where the guests heard of the copy already,
/// or once they hear of it.
async fn invited_into<B: Backend>(journey: &Journey<B>, copy: &str, email: &str) {
    let answered = journey
        .server
        .post("/api/guests/invitations")
        .json(&json!({
            "subject": format!("reading_copy:{copy}"),
            "for": "people",
            "emails": [email],
        }))
        .await
        .status_code();

    assert!(
        [StatusCode::CREATED, StatusCode::ACCEPTED].contains(&answered),
        "a copy made a moment ago is invited into at once or once heard of, not refused: {answered}"
    );
}

/// Ada sharing a new reading copy of the project with lena's address.
async fn a_copy_shared_with_lena<B: Backend>(journey: &Journey<B>, project: &str) {
    let copy = journey.reading_copy(project).await;
    crate::journeys::invited_into(journey, &copy, "lena@example.com").await;
}

pub async fn an_address_unsubscribed_by_the_line_in_a_mail_is_mailed_nothing_until_it_resubscribes<
    B: Backend,
>() {
    // given: a reading copy shared with lena's address, its mail ending with the line that stops every mail
    let journey = Journey::<B>::signed_in("unsubscribed").await;
    let server = &journey.server;
    let project = journey.project("Unsubscribed").await;
    crate::journeys::a_copy_shared_with_lena(&journey, &project).await;
    let drop = journey
        .drop
        .as_ref()
        .expect("a journey signed in has a mail drop");
    let token = crate::journeys::link_mailed_to(drop, "lena@example.com", "/unsubscribe#")
        .await
        .expect("the share should have been mailed with the line to stop every mail");

    // when: she follows it, signed out
    server
        .post(&format!("/api/blocks/unsubscribe?token={token}"))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: notifications hears that her address blocks mail from the instance
    let mail_blocked =
        "SELECT count(*) FROM kept_blocks WHERE subject_kind = 'instance' AND active";
    assert!(
        until(|| async { journey.backend.count("notifications", mail_blocked).await == 1 }).await,
        "notifications hears of the block"
    );

    // when: ada shares another copy with her
    crate::journeys::a_copy_shared_with_lena(&journey, &project).await;

    // then: ada is told the share did not reach lena's address, and no second mail goes out
    assert!(
        until(|| async {
            let noticed: Value = server
                .get("/api/notifications?channel=bell")
                .await
                .json::<Value>()["notices"]
                .clone();
            noticed.as_array().is_some_and(|notices| {
                notices.iter().any(|notice| {
                    notice["about"]["kind"] == "not-delivered"
                        && notice["about"]["to"] == "lena@example.com"
                })
            })
        })
        .await,
        "the share's mail is held back"
    );
    assert_eq!(
        crate::journeys::mails_dropped_for(drop, "lena@example.com"),
        1
    );

    // when: she asks to be mailed again, and ada shares a third copy
    server
        .post(&format!("/api/blocks/resubscribe?token={token}"))
        .clear_cookies()
        .await
        .assert_status(StatusCode::NO_CONTENT);
    assert!(
        until(|| async { journey.backend.count("notifications", mail_blocked).await == 0 }).await,
        "notifications hears the block lifted"
    );
    crate::journeys::a_copy_shared_with_lena(&journey, &project).await;

    // then: it is mailed to her again
    assert!(
        until(|| async { crate::journeys::mails_dropped_for(drop, "lena@example.com") == 2 }).await,
        "the third share is mailed"
    );
    journey.end().await;
}

pub async fn a_server_keeps_an_address_signed_up_in_the_accounts_database<B: Backend>() {
    // given: a server with accounts
    let journey = Journey::<B>::with_accounts().await;

    // when: an address signs up
    journey
        .server
        .post("/api/accounts")
        .json(&json!({ "email": "ada@example.com", "name": "Ada", "password": "correct horse battery" }))
        .await
        .assert_status(StatusCode::ACCEPTED);

    // then: the accounts' database keeps it and the one event
    assert_eq!(
        journey
            .backend
            .read("accounts", "SELECT email FROM account_email_addresses")
            .await,
        vec!["ada@example.com".to_owned()]
    );
    assert_eq!(
        journey
            .backend
            .count("accounts", "SELECT count(*) FROM events")
            .await,
        1
    );
    journey.end().await;
}

#[macro_export]
macro_rules! journeys {
    ($backend:ty) => {
        $crate::journeys!($backend:
            a_project_is_read_back_and_left_waiting_to_be_announced,
            a_server_keeps_an_address_signed_up_in_the_accounts_database,
            a_captured_idea_is_read_back_and_left_waiting_to_be_announced,
            what_was_written_survives_a_second_api_built_on_the_same_databases,
            every_feature_keeps_its_rows_where_it_was_told_to,
            without_accounts_nothing_is_written_in_a_project_never_started_or_in_the_trash,
            a_relay_carries_what_was_captured_all_the_way_to_its_catalog,
            deleting_a_project_sweeps_away_everything_it_held,
            discarding_an_idea_unlinks_it_from_every_scene,
            purging_a_scene_takes_it_out_of_the_book,
            a_project_trash_lists_what_was_deleted_until_it_is_restored_or_purged,
            a_book_is_read_as_its_project_and_its_outline_tell_it,
            linking_an_idea_is_announced_and_relayed,
            an_idea_appears_wherever_it_was_noted_or_linked_until_discarded,
            whoever_starts_a_project_owns_it,
            the_appearances_of_an_idea_are_there_only_for_whoever_may_read_its_project,
            the_board_of_a_project_is_there_only_for_whoever_may_read_its_project,
            the_outline_of_a_project_is_there_only_for_whoever_may_read_its_project,
            the_scenes_of_a_project_are_there_only_for_whoever_may_read_its_project,
            the_members_of_a_project_are_listed_for_whoever_may_read_it,
            an_account_invited_into_a_project_joins_it_by_taking_the_invitation_up,
            the_owner_of_a_deleted_project_neither_lists_its_members_nor_invites_into_it,
            an_account_is_told_in_the_application_what_it_is_invited_into_and_joins_there,
            an_account_turns_down_in_the_application_what_it_is_invited_into,
            an_account_signed_out_turns_down_by_the_link_what_it_is_invited_into,
            a_draft_in_a_reading_copy_is_kept_in_the_feedback_database_and_erased_once_deleted,
            a_deleted_reading_copy_takes_its_feedback_with_it,
            a_deleted_project_takes_the_feedback_in_its_copies_with_it,
            a_guest_joins_through_an_invitation_kept_in_the_guests_database,
            an_account_keeps_a_project_from_inviting_it_and_allows_it_again,
            a_project_an_account_blocks_invites_it_unseen_until_it_is_allowed_again,
            an_address_blocking_a_project_is_not_invited_and_finds_the_block_once_it_signs_up,
            an_address_allows_a_project_again_through_a_link_mailed_to_it,
            an_account_blocking_by_the_forget_link_finds_the_block_with_its_account,
            an_address_unsubscribed_by_the_line_in_a_mail_is_mailed_nothing_until_it_resubscribes,
            a_known_account_picked_is_told_by_a_notice_and_joins_through_it_as_itself,
            an_owner_picks_someone_she_works_with_into_another_project_who_joins_there,
            a_deleted_account_leaves_what_it_gave_naming_nobody_and_nothing_else_of_its_own,
            a_guest_forgotten_by_their_own_ask_or_by_the_link_in_a_mail_keeps_the_place_of_their_comments_and_not_their_words,
            feedback_a_guest_gives_is_told_a_member_watching_by_the_bell_and_by_mail_naming_the_guest,
        );
    };
    ($backend:ty: $($journey:ident),+ $(,)?) => {
        $(
            #[tokio::test(flavor = "multi_thread")]
            async fn $journey() {
                journeys::$journey::<$backend>().await;
            }
        )+
    };
}
