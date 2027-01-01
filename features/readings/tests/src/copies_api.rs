use std::sync::Arc;

use access::{HearsAccess, InMemoryAccess, Role};
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use clock::FixedClock;
use eventsourcing::{AccountId, Agent, GuestId, Version};
use guests_contract::{JOINED, LET_BACK_IN, SHUT_OUT};
use guests_support::{KnownGuestAccess, Subject};
use messaging::Message;
use readings_catalog::InMemoryKnownWorks;
use readings_contract::{
    ContentsDTO, ExtentDTO, ListedReadingCopyDTO, MakeReadingCopyRequest, PartDTO, ReadingCopyDTO,
    SharedDTO, refused,
};
use readings_core::{MAKING_READING_COPIES_ALLOWED, ReadingCopyContents, ReadingCopyId};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use crate::wiring;
use crate::wiring::{Bench, Wired};

const LOOM: &str = "project_loom";

struct Readings {
    wired: Wired,
    clock: Arc<FixedClock>,
}

fn started() -> OffsetDateTime {
    clock::at(1_700_000_000)
}

/// The readings with accounts, where Hedy owns the loom and Ada reads it; nobody else is a member of anything.
async fn readings() -> Readings {
    let clock = Arc::new(FixedClock::new(started()));

    readings_on(
        wiring::a_workbench_with_accounts(clock.clone()).await,
        clock,
    )
    .await
}

/// The readings as `readings` sets them up, but keeping the works they hear of in place of the sample work.
async fn readings_keeping_works() -> Readings {
    let clock = Arc::new(FixedClock::new(started()));
    let sample = Bench::sample(clock.clone());
    let wired = Bench {
        access: Arc::new(InMemoryAccess::new()),
        with_accounts: true,
        works: Arc::new(InMemoryKnownWorks::new(sample.tombstones.clone())),
        ..sample
    }
    .wired()
    .await;

    readings_on(wired, clock).await
}

/// Hedy made owner and Ada reader of the loom, in the readings given.
async fn readings_on(wired: Wired, clock: Arc<FixedClock>) -> Readings {
    for (account, version, role) in [
        ("account_hedy", 1, Role::Owner),
        ("account_ada", 2, Role::Reader),
    ] {
        wired
            .readings
            .remember_role(
                None,
                LOOM,
                &AccountId::from(account),
                Version::of(version),
                Some(role),
            )
            .await
            .expect("remembering should succeed");
    }

    Readings { wired, clock }
}

fn account(named: &str) -> Agent {
    Agent::Account(AccountId::from(named))
}

impl Readings {
    fn as_(&self, agent: Agent) -> TestServer {
        self.wired.served_as(agent)
    }

    fn hedy(&self) -> TestServer {
        self.as_(account("account_hedy"))
    }

    fn ada(&self) -> TestServer {
        self.as_(account("account_ada"))
    }

    fn later(&self, by: Duration) {
        self.clock.set(started() + by);
    }

    /// The project's copies as listed for whoever asks, once every change has reached the list.
    async fn listed(&self, server: &TestServer) -> Vec<ListedReadingCopyDTO> {
        self.wired.settle().await;
        let response = server
            .get(&format!("/readings/copies?project={LOOM}"))
            .await;
        response.assert_status_ok();

        response.json::<Vec<ListedReadingCopyDTO>>()
    }
}

fn asked_for(name: &str, shared: SharedDTO) -> MakeReadingCopyRequest {
    MakeReadingCopyRequest {
        project: LOOM.to_owned(),
        name: name.to_owned(),
        shared,
        open_until: Some("2023-12-14T00:00:00Z".to_owned()),
        deleted_on: Some("2024-02-14T00:00:00Z".to_owned()),
    }
}

fn both_sections() -> SharedDTO {
    SharedDTO::Sections {
        first: "section_morning".to_owned(),
        last: "section_market".to_owned(),
    }
}

async fn made(server: &TestServer, name: &str) -> ListedReadingCopyDTO {
    let response = server
        .post("/readings/copies")
        .json(&asked_for(name, both_sections()))
        .await;
    response.assert_status(StatusCode::CREATED);

    response.json::<ListedReadingCopyDTO>()
}

fn refusal(response: &TestResponse) -> Value {
    response.json::<Value>()["type"].clone()
}

#[tokio::test]
async fn a_copy_made_is_listed_for_every_member_as_it_was_made() {
    // given: the readings
    let readings = readings().await;

    // when: a reader makes a copy of both sections, open for a month and kept for three
    let made = made(&readings.ada(), "For Lena").await;

    // then: it answers as made by them, holding two sections, open, with its times
    assert_eq!(made.name, "For Lena");
    assert_eq!(made.extent, ExtentDTO::Sections { count: 2 });
    assert_eq!(made.open_until.as_deref(), Some("2023-12-14T00:00:00Z"));
    assert_eq!(made.deleted_on.as_deref(), Some("2024-02-14T00:00:00Z"));
    assert!(made.open);
    assert!(made.made_by_you);
    assert!(made.may_change);
    // and: they find it listed just so
    assert_eq!(readings.listed(&readings.ada()).await, vec![made.clone()]);
    // and: the owner finds it listed as made by someone else, though they may change it
    let [for_the_owner] = readings
        .listed(&readings.hedy())
        .await
        .try_into()
        .expect("one copy");
    assert_eq!(for_the_owner.id, made.id);
    assert!(!for_the_owner.made_by_you);
    assert!(for_the_owner.may_change);
}

#[tokio::test]
async fn the_copies_of_a_project_are_listed_newest_first() {
    // given: three copies made a day apart
    let readings = readings().await;
    for (day, name) in ["First", "Second", "Third"].into_iter().enumerate() {
        readings.later(Duration::days(day as i64));
        made(&readings.hedy(), name).await;
    }

    // when: the project's copies are asked for
    let names: Vec<String> = readings
        .listed(&readings.hedy())
        .await
        .into_iter()
        .map(|copy| copy.name)
        .collect();

    // then: the newest comes first
    assert_eq!(names, ["Third", "Second", "First"]);
}

#[tokio::test]
async fn a_copy_closes_once_its_opening_has_passed() {
    // given: a copy open for a month
    let readings = readings().await;
    made(&readings.hedy(), "For Lena").await;

    // when: two months pass
    readings.later(Duration::days(60));

    // then: it is listed as closed
    assert!(!readings.listed(&readings.hedy()).await[0].open);
}

/// What each part of a copy is, as `section` or `scene` and its id.
fn shape(read: &ReadingCopyDTO) -> Vec<String> {
    read.contents
        .parts
        .iter()
        .map(|part| match part {
            PartDTO::Section { section, .. } => format!("section {section}"),
            PartDTO::Scene { scene, .. } => format!("scene {scene}"),
        })
        .collect()
}

async fn read(readings: &Readings, made: &ListedReadingCopyDTO) -> ReadingCopyDTO {
    readings
        .hedy()
        .get(&format!("/readings/copies/{}", made.id))
        .await
        .json::<ReadingCopyDTO>()
}

#[tokio::test]
async fn a_copy_answers_with_what_it_holds() {
    // given: a copy of both sections of the work
    let readings = readings().await;
    let made = made(&readings.hedy(), "For Lena").await;

    // when: it is asked for
    let read = read(&readings, &made).await;

    // then: it is the copy listed, with the work's title and both sections with their scenes and words
    assert_eq!(read.copy, made);
    assert_eq!(read.contents.project, LOOM);
    assert_eq!(read.contents.title, "The Loom");
    assert_eq!(
        shape(&read),
        [
            "section section_morning",
            "scene scene_harbour",
            "scene scene_wall",
            "section section_market",
            "scene scene_stalls",
        ]
    );
    assert!(
        serde_json::to_string(&read.contents)
            .expect("contents are plain data")
            .contains("she had stopped pretending she was counting at all.")
    );
}

/// The loom's details as the projects feature tells them at a version, written in a language.
fn details_in(language: &str, version: u64) -> Message {
    eventpublishing::published(
        projects_contract::DETAILS_CHANGED,
        "project",
        LOOM,
        version,
        json!({ "version": 0, "name": "DETAILS_CHANGED", "language": language, "quotation": null, "description": "" }),
        &account("account_hedy"),
        started(),
    )
}

#[tokio::test]
async fn a_copy_holds_the_language_of_the_work_as_it_was_when_the_copy_was_made() {
    // given: the loom kept with its title, written in German
    let readings = readings_keeping_works().await;
    readings
        .wired
        .readings
        .remember_work_title(None, LOOM, "Der Webstuhl", 1)
        .await
        .expect("keeping the title should succeed");
    readings.wired.told(details_in("de", 2)).await;

    // when: a copy of the whole work is made, and the work is written in French afterwards
    let response = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for("For Lena", SharedDTO::Work))
        .await;
    response.assert_status(StatusCode::CREATED);
    let made = response.json::<ListedReadingCopyDTO>();
    readings.wired.told(details_in("fr", 3)).await;

    // then: the copy is in German, and the live work in French
    assert_eq!(
        read(&readings, &made).await.contents.language.as_deref(),
        Some("de")
    );
    let live = readings
        .hedy()
        .get(&format!("/readings/live?project={LOOM}"))
        .await;
    live.assert_status_ok();
    assert_eq!(
        live.json::<ContentsDTO>().language.as_deref(),
        Some("fr"),
        "the live work follows the project's details as they change"
    );
}

#[tokio::test]
async fn a_copy_of_scenes_holds_the_sections_they_stand_in() {
    // given: a copy of the work from its second scene to its last
    let readings = readings().await;
    let response = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for(
            "Wall to stalls",
            SharedDTO::Scenes {
                first: "scene_wall".to_owned(),
                last: "scene_stalls".to_owned(),
            },
        ))
        .await;
    response.assert_status(StatusCode::CREATED);
    let made = response.json::<ListedReadingCopyDTO>();

    // expect: it holds those scenes, under the section the first stands in and the one between
    assert_eq!(
        shape(&read(&readings, &made).await),
        [
            "section section_morning",
            "scene scene_wall",
            "section section_market",
            "scene scene_stalls",
        ]
    );
}

#[tokio::test]
async fn a_copy_nobody_made_is_not_there() {
    // given: the readings
    let readings = readings().await;

    // expect: a copy nobody made, or that could be no copy at all, is not there
    for nobody_made in [
        ReadingCopyId::generate(started()).to_string(),
        "nonsense".to_owned(),
    ] {
        readings
            .hedy()
            .get(&format!("/readings/copies/{nobody_made}"))
            .await
            .assert_status(StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn a_copy_of_scenes_in_a_row_counts_them_across_sections() {
    // given: a copy asked for from the first scene of one section to the last of the next
    let readings = readings().await;
    let asked = asked_for(
        "Harbour to stalls",
        SharedDTO::Scenes {
            first: "scene_harbour".to_owned(),
            last: "scene_stalls".to_owned(),
        },
    );

    // when: it is made
    let response = readings.hedy().post("/readings/copies").json(&asked).await;

    // then: it holds the three scenes
    response.assert_status(StatusCode::CREATED);
    assert_eq!(
        response.json::<ListedReadingCopyDTO>().extent,
        ExtentDTO::Scenes { count: 3 }
    );
}

#[tokio::test]
async fn a_copy_of_what_is_not_in_the_work_is_refused() {
    // given: the readings
    let readings = readings().await;

    // expect: a section the work does not hold, or a run that ends before it begins, is refused
    for shared in [
        SharedDTO::Sections {
            first: "section_morning".to_owned(),
            last: "section_gone".to_owned(),
        },
        SharedDTO::Scenes {
            first: "scene_wall".to_owned(),
            last: "scene_harbour".to_owned(),
        },
    ] {
        let response = readings
            .hedy()
            .post("/readings/copies")
            .json(&asked_for("Nowhere", shared))
            .await;
        response.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(refusal(&response), refused::OUTSIDE_THE_WORK);
    }
    // and: no copy was made
    assert_eq!(readings.listed(&readings.hedy()).await, vec![]);
}

#[tokio::test]
async fn a_copy_with_a_blank_name_or_open_beyond_its_deletion_is_refused() {
    // given: the readings
    let readings = readings().await;
    let mut open_too_long = asked_for("For Lena", both_sections());
    open_too_long.open_until = None;

    // expect: a blank name is refused
    let blank = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for("   ", both_sections()))
        .await;
    blank.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&blank), refused::NAME_BLANK);
    // and: a copy open with no end, though it is deleted, is refused
    let beyond = readings
        .hedy()
        .post("/readings/copies")
        .json(&open_too_long)
        .await;
    beyond.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal(&beyond), refused::OPEN_BEYOND_DELETION);
}

#[tokio::test]
async fn a_moment_that_cannot_be_read_is_refused() {
    // given: a copy asked for with a moment that is none
    let mut asked = asked_for("For Lena", both_sections());
    asked.open_until = Some("next tuesday".to_owned());

    // when: it is asked for
    let response = readings()
        .await
        .hedy()
        .post("/readings/copies")
        .json(&asked)
        .await;

    // then: it is refused as unreadable
    response.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal(&response), refused::MOMENT_UNREADABLE);
}

#[tokio::test]
async fn a_copy_renamed_is_listed_under_its_new_name() {
    // given: a copy a reader made
    let readings = readings().await;
    let made = made(&readings.ada(), "For Lena").await;

    // when: they rename it
    let renamed = readings
        .ada()
        .put(&format!("/readings/copies/{}/name", made.id))
        .json(&json!({ "name": "For Lena, again" }))
        .await;

    // then: it answers and is listed under its new name
    renamed.assert_status_ok();
    assert_eq!(
        renamed.json::<ListedReadingCopyDTO>().name,
        "For Lena, again"
    );
    assert_eq!(
        readings.listed(&readings.hedy()).await[0].name,
        "For Lena, again"
    );
}

#[tokio::test]
async fn the_times_of_a_copy_move_later_and_never_earlier() {
    // given: a copy open for a month and kept for three
    let readings = readings().await;
    let made = made(&readings.hedy(), "For Lena").await;
    let times = format!("/readings/copies/{}/times", made.id);

    // when: it is opened until later, and kept for good
    let extended = readings
        .hedy()
        .put(&times)
        .json(&json!({ "open_until": "2024-01-14T00:00:00Z", "deleted_on": null }))
        .await;

    // then: it answers with its new times
    extended.assert_status_ok();
    let extended = extended.json::<ListedReadingCopyDTO>();
    assert_eq!(extended.open_until.as_deref(), Some("2024-01-14T00:00:00Z"));
    assert_eq!(extended.deleted_on, None);
    // and: moving its opening earlier again is refused
    let earlier = readings
        .hedy()
        .put(&times)
        .json(&json!({ "open_until": "2023-12-14T00:00:00Z", "deleted_on": null }))
        .await;
    earlier.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal(&earlier), refused::TIMES_EARLIER);
}

#[tokio::test]
async fn a_copy_deleted_is_gone() {
    // given: a copy
    let readings = readings().await;
    let made = made(&readings.hedy(), "For Lena").await;
    let copy = format!("/readings/copies/{}", made.id);

    // when: it is deleted
    readings
        .hedy()
        .delete(&copy)
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: what it held is gone with it
    let id = made
        .id
        .parse::<ReadingCopyId>()
        .expect("a copy's id reads back");
    assert_eq!(
        readings
            .wired
            .contents
            .contents_of(&id)
            .await
            .expect("asking should succeed"),
        None
    );
    // and: it is neither listed nor there, and deleting it again finds nothing
    assert_eq!(readings.listed(&readings.hedy()).await, vec![]);
    readings
        .hedy()
        .get(&copy)
        .await
        .assert_status(StatusCode::NOT_FOUND);
    readings
        .hedy()
        .delete(&copy)
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_late_message_about_a_copy_since_deleted_does_not_bring_it_back() {
    // given: a copy made, listed, and deleted
    let readings = readings().await;
    let made = made(&readings.hedy(), "For Lena").await;
    readings.listed(&readings.hedy()).await;
    readings
        .hedy()
        .delete(&format!("/readings/copies/{}", made.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    readings.wired.settle().await;

    // when: the message that it was made arrives once more
    readings
        .wired
        .readings
        .catalogue(
            None,
            &made
                .id
                .parse::<ReadingCopyId>()
                .expect("a copy's id reads back"),
        )
        .await
        .expect("cataloguing should succeed");

    // then: it stays gone, as the list is kept from the copy as it stands
    assert_eq!(readings.listed(&readings.hedy()).await, vec![]);
}

#[tokio::test]
async fn copies_are_deleted_once_their_deletion_has_come_and_those_kept_for_good_stay() {
    // given: a copy deleted after three months, and one kept for good
    let readings = readings().await;
    let due = made(&readings.hedy(), "For Lena").await;
    let mut kept_for_good = asked_for("Kept", both_sections());
    kept_for_good.deleted_on = None;
    readings
        .hedy()
        .post("/readings/copies")
        .json(&kept_for_good)
        .await
        .assert_status(StatusCode::CREATED);
    readings.wired.settle().await;

    // expect: none is deleted before its day
    assert_eq!(
        readings
            .wired
            .readings
            .delete_due_copies(10)
            .await
            .expect("deleting should succeed"),
        0
    );

    // when: the day it is deleted on has come
    readings.later(Duration::days(92));
    let deleted = readings
        .wired
        .readings
        .delete_due_copies(10)
        .await
        .expect("deleting should succeed");

    // then: that copy is deleted, with what it held
    assert_eq!(deleted, 1);
    readings
        .hedy()
        .get(&format!("/readings/copies/{}", due.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    let id = due
        .id
        .parse::<ReadingCopyId>()
        .expect("a copy's id reads back");
    assert_eq!(
        readings
            .wired
            .contents
            .contents_of(&id)
            .await
            .expect("asking should succeed"),
        None
    );
    // and: deleting again before the list has heard of it deletes nothing more
    assert_eq!(
        readings
            .wired
            .readings
            .delete_due_copies(10)
            .await
            .expect("deleting should succeed"),
        0
    );
    // and: only the copy kept for good is listed
    let names: Vec<String> = readings
        .listed(&readings.hedy())
        .await
        .into_iter()
        .map(|copy| copy.name)
        .collect();
    assert_eq!(names, ["Kept"]);
}

#[tokio::test]
async fn every_copy_of_a_deleted_project_is_deleted_with_what_it_holds() {
    // given: two copies of the project, made by different members
    let readings = readings().await;
    let hedys = made(&readings.hedy(), "For Lena").await;
    readings.later(Duration::HOUR);
    let adas = made(&readings.ada(), "Ada's").await;

    // when: the project is deleted
    readings
        .wired
        .told(eventpublishing::published(
            projects_contract::DELETED,
            "project",
            LOOM,
            9,
            json!({ "version": 9, "name": "DELETED" }),
            &Agent::System,
            started(),
        ))
        .await;

    // then: both are deleted, with what they held
    for copy in [&hedys, &adas] {
        let id = copy
            .id
            .parse::<ReadingCopyId>()
            .expect("a copy's id reads back");
        assert_eq!(
            readings
                .wired
                .contents
                .contents_of(&id)
                .await
                .expect("asking should succeed"),
            None,
            "{}",
            copy.name
        );
        readings
            .hedy()
            .get(&format!("/readings/copies/{}", copy.id))
            .await
            .assert_status(StatusCode::NOT_FOUND);
    }
    // and: none is listed, while the project is no longer there for its members
    assert!(
        readings
            .wired
            .readings
            .copies_of(LOOM, &Agent::System)
            .await
            .expect("listing should succeed")
            .is_empty()
    );
    readings
        .hedy()
        .get(&format!("/readings/copies?project={LOOM}"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

/// The guests telling that a guest joined a copy.
fn guest_joined(guest: &str, copy: &str) -> Message {
    eventpublishing::published(
        JOINED,
        "guest",
        guest,
        1,
        json!({
            "version": 1,
            "name": "JOINED",
            "invitation": "guest_invitation_1",
            "subject": format!("reading_copy:{copy}"),
            "guest_name": "Priya",
        }),
        &Agent::Guest(GuestId::from(guest)),
        started(),
    )
}

/// The guests telling that an account outside the project joined a copy as itself.
fn account_joined(account: &str, copy: &str) -> Message {
    eventpublishing::published(
        JOINED,
        "guest",
        "guest_of_marta",
        1,
        json!({
            "version": 1,
            "name": "JOINED",
            "invitation": "guest_invitation_1",
            "subject": format!("reading_copy:{copy}"),
            "account": account,
        }),
        &Agent::Account(AccountId::from(account)),
        started(),
    )
}

#[tokio::test]
async fn an_account_that_joined_a_copy_reads_it_as_itself_and_nothing_else_of_the_project() {
    // given: two copies of the loom, and marta, an account outside the project, who joined the first as herself
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    let other = made(&readings.hedy(), "For Lena").await;
    readings
        .wired
        .told(account_joined("account_marta", &joined.id))
        .await;
    let marta = readings.as_(Agent::Account(AccountId::from("account_marta")));

    // when: she asks for the copy she joined
    let read = marta.get(&format!("/readings/copies/{}", joined.id)).await;

    // then: it answers with what it holds, hers to read and not to change
    read.assert_status_ok();
    let read = read.json::<ReadingCopyDTO>();
    assert_eq!(read.copy.name, "For the writing group");
    assert!(!read.copy.may_change);
    // and: the other copy is not there for her, nor the project's copies listed
    marta
        .get(&format!("/readings/copies/{}", other.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    marta
        .get(&format!("/readings/copies?project={LOOM}"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: a guest of the same name is not let in through her
    readings
        .as_(Agent::Guest(GuestId::from("account_marta")))
        .get(&format!("/readings/copies/{}", joined.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

/// The guests telling that a guest was shut out of a copy, or let back in, at a version of the guest.
fn guest_let(guest: &str, copy: &str, version: u64, shut_out: bool) -> Message {
    let (routing, name) = match shut_out {
        true => (SHUT_OUT, "SHUT_OUT"),
        false => (LET_BACK_IN, "LET_BACK_IN"),
    };

    eventpublishing::published_in_context(
        routing,
        "guest",
        guest,
        version,
        json!({ "version": 0, "name": name }),
        json!({ "project": LOOM, "subject": format!("reading_copy:{copy}") }),
        &Agent::Account(AccountId::from("account_hedy")),
        started(),
    )
}

#[tokio::test]
async fn a_guest_shut_out_reads_their_copy_no_more_until_let_back_in() {
    // given: a copy priya joined
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    readings
        .wired
        .told(guest_joined("guest_priya", &joined.id))
        .await;
    let priya = readings.as_(Agent::Guest(GuestId::from("guest_priya")));
    let read = || priya.get(&format!("/readings/copies/{}", joined.id));
    read().await.assert_status_ok();

    // when: she is shut out
    readings
        .wired
        .told(guest_let("guest_priya", &joined.id, 2, true))
        .await;

    // then: the copy is not there for her
    read().await.assert_status(StatusCode::NOT_FOUND);

    // when: she is let back in
    readings
        .wired
        .told(guest_let("guest_priya", &joined.id, 3, false))
        .await;

    // then: she reads it again
    read().await.assert_status_ok();
}

#[tokio::test]
async fn whoever_came_by_a_link_reads_a_copy_no_more_once_it_closes_while_its_members_still_do() {
    // given: a copy open for a month, which priya joined as a guest and marta as an account outside the project
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    readings
        .wired
        .told(guest_joined("guest_priya", &joined.id))
        .await;
    readings
        .wired
        .told(account_joined("account_marta", &joined.id))
        .await;
    let path = format!("/readings/copies/{}", joined.id);
    let priya = readings.as_(Agent::Guest(GuestId::from("guest_priya")));
    let marta = readings.as_(Agent::Account(AccountId::from("account_marta")));
    priya.get(&path).await.assert_status_ok();
    marta.get(&path).await.assert_status_ok();

    // when: two months pass, and the copy closes
    readings.later(Duration::days(60));

    // then: it is not there for the guest, nor for the account that came by the link
    priya.get(&path).await.assert_status(StatusCode::NOT_FOUND);
    marta.get(&path).await.assert_status(StatusCode::NOT_FOUND);
    // and: the project's members still read it
    readings.hedy().get(&path).await.assert_status_ok();
}

#[tokio::test]
async fn while_its_project_lies_in_the_trash_nobody_who_came_by_a_link_reads_a_copy() {
    // given: a copy priya joined as a guest and marta as an account outside the project
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    readings
        .wired
        .told(guest_joined("guest_priya", &joined.id))
        .await;
    readings
        .wired
        .told(account_joined("account_marta", &joined.id))
        .await;
    let path = format!("/readings/copies/{}", joined.id);
    let priya = readings.as_(Agent::Guest(GuestId::from("guest_priya")));
    let marta = readings.as_(Agent::Account(AccountId::from("account_marta")));

    // when: the project is put in the trash
    readings
        .wired
        .readings
        .remember_trash(None, LOOM, Version::of(1), true)
        .await
        .expect("remembering should succeed");

    // then: the copy is not there for either of them
    priya.get(&path).await.assert_status(StatusCode::NOT_FOUND);
    marta.get(&path).await.assert_status(StatusCode::NOT_FOUND);

    // when: the project is taken out of the trash again
    readings
        .wired
        .readings
        .remember_trash(None, LOOM, Version::of(2), false)
        .await
        .expect("remembering should succeed");

    // then: both read it again
    priya.get(&path).await.assert_status_ok();
    marta.get(&path).await.assert_status_ok();
}

#[tokio::test]
async fn a_guest_reads_the_copy_they_joined_and_nothing_else() {
    // given: two copies of the loom, and priya, who joined the first
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    let other = made(&readings.hedy(), "For Lena").await;
    readings
        .wired
        .told(guest_joined("guest_priya", &joined.id))
        .await;
    let priya = readings.as_(Agent::Guest(GuestId::from("guest_priya")));

    // when: she asks for the copy she joined
    let read = priya.get(&format!("/readings/copies/{}", joined.id)).await;

    // then: it answers with what it holds, hers to read and not to change
    read.assert_status_ok();
    let read = read.json::<ReadingCopyDTO>();
    assert_eq!(read.copy.name, "For the writing group");
    assert!(!read.copy.may_change);
    assert_eq!(read.contents.title, "The Loom");
    // and: the other copy is not there for her
    priya
        .get(&format!("/readings/copies/{}", other.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: nothing else of the readings admits her, the project's copies listed, nor the copy deleted
    priya
        .get(&format!("/readings/copies?project={LOOM}"))
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    priya
        .delete(&format!("/readings/copies/{}", joined.id))
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    // and: a guest who joined nothing finds nothing
    readings
        .as_(Agent::Guest(GuestId::from("guest_mallory")))
        .get(&format!("/readings/copies/{}", joined.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

async fn subjects_of(readings: &Readings, guest: &str) -> Vec<Subject> {
    readings
        .wired
        .guest_access
        .subjects_of(&Agent::Guest(GuestId::from(guest)))
        .await
        .expect("asking should succeed")
}

#[tokio::test]
async fn the_guests_of_a_deleted_copy_are_forgotten_with_it() {
    // given: a copy priya joined
    let readings = readings().await;
    let joined = made(&readings.hedy(), "For the writing group").await;
    readings
        .wired
        .told(guest_joined("guest_priya", &joined.id))
        .await;
    assert_eq!(
        subjects_of(&readings, "guest_priya").await,
        vec![Subject::new("reading_copy", &joined.id)]
    );

    // when: the copy is deleted
    readings
        .hedy()
        .delete(&format!("/readings/copies/{}", joined.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    readings.wired.settle().await;

    // then: nothing is kept of her reading it
    assert_eq!(subjects_of(&readings, "guest_priya").await, vec![]);
}

#[tokio::test]
async fn a_guest_heard_of_only_once_the_copy_is_deleted_is_kept_nowhere() {
    // given: a copy deleted
    let readings = readings().await;
    let deleted = made(&readings.hedy(), "For the writing group").await;
    readings
        .hedy()
        .delete(&format!("/readings/copies/{}", deleted.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    readings.wired.settle().await;

    // when: a guest who joined it is heard of only now
    readings
        .wired
        .told(guest_joined("guest_priya", &deleted.id))
        .await;

    // then: nothing is kept of her, as the copy's deletion would no longer forget it
    assert_eq!(subjects_of(&readings, "guest_priya").await, vec![]);
}

#[tokio::test]
async fn a_copy_refused_for_another_reason_uses_up_none_of_the_copies_of_the_hour() {
    // given: hedy, one copy short of those one may make each hour
    let readings = readings().await;
    for each in 1..MAKING_READING_COPIES_ALLOWED.most {
        made(&readings.hedy(), &format!("Draft {each}")).await;
    }

    // when: she makes one without a name
    let nameless = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for("  ", both_sections()))
        .await;

    // then: it is refused
    assert!(nameless.status_code().is_client_error());
    // and: her last copy of the hour is still made
    made(&readings.hedy(), "The last").await;
}

#[tokio::test]
async fn an_account_making_past_its_copies_of_the_hour_is_told_to_wait_and_others_are_not() {
    // given: hedy, a little past ten past the hour, having made the copies one may make each hour
    let readings = readings().await;
    for each in 0..MAKING_READING_COPIES_ALLOWED.most {
        made(&readings.hedy(), &format!("Draft {each}")).await;
    }

    // when: hedy makes one more
    let held_back = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for("One too many", both_sections()))
        .await;

    // then: hedy is told to wait until the next hour
    held_back.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(held_back.header("retry-after"), "2800");
    let problem = held_back.json::<Value>();
    assert_eq!(problem["type"], refused::TOO_OFTEN);
    assert_eq!(problem["minutes"], 47);
    // and: ada still makes one
    made(&readings.ada(), "Ada's").await;
    // and: hedy makes one again in the next hour
    readings.later(Duration::minutes(47));
    made(&readings.hedy(), "Next hour").await;
}

#[tokio::test]
async fn a_project_with_as_many_copies_as_it_may_have_is_told_there_is_no_room_for_another() {
    // given: the loom with as many copies as a project may have, made over several hours
    let readings = readings().await;
    let most = readings_core::READING_COPIES_PER_PROJECT.most();
    for each in 0..most {
        readings.later(Duration::hours((each / 25) as i64));
        made(&readings.hedy(), &format!("Draft {each}")).await;
    }

    // when: hedy makes one more
    let refused = readings
        .hedy()
        .post("/readings/copies")
        .json(&asked_for("One too many", both_sections()))
        .await;

    // then: she is told there is no room for it
    refused.assert_status(StatusCode::CONFLICT);
    let problem = refused.json::<Value>();
    assert_eq!(problem["type"], refused::LIMIT_REACHED);
    assert_eq!(problem["most"], most);
}
