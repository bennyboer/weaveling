use notifications_core::{InMemoryKnownProjects, ProjectParts};
use std::collections::BTreeMap;
use std::sync::Arc;

use axum::http::StatusCode;
use axum_test::TestServer;
use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, InMemoryEventStore, Version};
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_contract::{
    AboutDTO, ChannelDTO, ChooseChannelsRequest, InvitedIntoDTO, NoticeDTO, NotificationSettingDTO,
    NotificationSettingsDTO, OpenNoticesResponse, SharedDTO, refused, role,
};
use notifications_core::{
    About, AccountParts, AddressKey, Channels, FeedbackLink, GuestInvitationLink, HearsProjects,
    InMemoryAccountPeople, InvitationLink, InvitedInto, NoticeId, NoticeKind, NotificationStores,
    NotificationsCore, Person, ProjectLink, ReadingCopyLink, Recipient, Role, Sharable, Shared,
    Undelivered,
};
use serde_json::Value;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::InMemoryTransactions;

struct Served {
    notifications: NotificationsCore,
}

impl Served {
    fn as_agent(&self, agent: Agent) -> TestServer {
        TestServer::new(notifications_rest::router(self.notifications.clone()).served_as(agent))
    }

    fn as_account(&self, account: &str) -> TestServer {
        self.as_agent(Agent::Account(AccountId::from(account)))
    }

    async fn a_listed_notice_for_bo(&self, role: Role, by: Option<&str>) -> NoticeId {
        let notice = self
            .notifications
            .note(
                None,
                Recipient::Account(AccountId::from("account_bo")),
                About::RoleChanged {
                    project: ProjectLink::from("project_1"),
                    role,
                    by: by.map(AccountId::from),
                },
            )
            .await
            .expect("noting should succeed")
            .expect("its project is not deleted");
        self.catalogued(&notice).await;

        notice
    }

    async fn catalogued(&self, notice: &NoticeId) {
        self.notifications
            .catalogue(None, notice)
            .await
            .expect("cataloguing should succeed");
    }

    async fn standing_of(&self, notice: &NoticeId) -> (bool, Version) {
        let standing = self
            .notifications
            .read(
                &notice.to_string(),
                &Agent::Account(AccountId::from("account_bo")),
            )
            .await
            .expect("bo's notice is there");

        (standing.state.is_dismissed(), standing.version)
    }
}

fn a_workbench() -> Served {
    let tombstones = InMemoryTombstones::new();
    Served {
        notifications: NotificationsCore::new(
            NotificationStores {
                notice_store: Arc::new(InMemoryEventStore::new()),
                settings_store: Arc::new(InMemoryEventStore::new()),
                transactions: Arc::new(InMemoryTransactions::new()),
                catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
                accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(
                    tombstones.clone(),
                ))),
                projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(
                    tombstones.clone(),
                ))),
                tombstones: Arc::new(tombstones.clone()),
            },
            Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
            Arc::new(FixedClock::new(
                OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("a plausible moment"),
            )),
            AddressKey::drawn(),
        ),
    }
}

async fn listed(server: &TestServer) -> Vec<NoticeDTO> {
    open_in_the_bell(server).await.notices
}

async fn open_in_the_bell(server: &TestServer) -> OpenNoticesResponse {
    let answered = server.get("/notifications?channel=bell").await;
    answered.assert_status_ok();

    answered.json()
}

#[test]
fn a_role_is_named_alike_in_the_mails_and_on_the_wire() {
    // expect: each role's name in the core is the one the wire tells
    for (named, told) in [
        (Role::Owner, role::OWNER),
        (Role::Author, role::AUTHOR),
        (Role::Reader, role::READER),
    ] {
        assert_eq!(
            named.name(),
            told,
            "the client reads a role by the name the wire tells, and the mails select their words by it"
        );
    }
}

#[tokio::test]
async fn the_newest_fifty_open_notices_are_listed_and_all_of_them_are_counted() {
    // given: fifty-one listed notices for bo
    let served = a_workbench();
    for _ in 0..51 {
        served.a_listed_notice_for_bo(Role::Reader, None).await;
    }

    // when: bo lists its open notices
    let open = open_in_the_bell(&served.as_account("account_bo")).await;

    // then: fifty are listed, and fifty-one counted
    assert_eq!(open.notices.len(), 50);
    assert_eq!(open.count, 51);
}

#[tokio::test]
async fn ones_own_open_notice_is_read_alone_as_it_is_listed() {
    // given: a listed notice for bo
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Author, None).await;
    let bo_s = served.as_account("account_bo");

    // when: bo reads it alone
    let answered = bo_s
        .get(&format!("/notifications/{notice}?channel=bell"))
        .await;

    // then: it is as listed
    answered.assert_status_ok();
    assert_eq!(answered.json::<NoticeDTO>(), listed(&bo_s).await[0]);
    // and: cy is not told of it
    served
        .as_account("account_cy")
        .get(&format!("/notifications/{notice}?channel=bell"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
    // and: it is not there by mail, which it does not come by
    bo_s.get(&format!("/notifications/{notice}?channel=mail"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_dismissed_notice_is_not_there_to_read_alone() {
    // given: a notice of bo's that bo dismissed
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Reader, None).await;
    let bo_s = served.as_account("account_bo");
    bo_s.post(&format!("/notifications/{notice}/dismissed"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // expect: reading it alone finds nothing
    bo_s.get(&format!("/notifications/{notice}?channel=bell"))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn ones_own_open_notices_are_listed_with_what_they_are_about() {
    // given: a listed notice for bo
    let served = a_workbench();
    let notice = served
        .a_listed_notice_for_bo(Role::Author, Some("account_ada"))
        .await;
    // and: who changed the role and the project known by name
    served
        .notifications
        .remember_person(
            None,
            &Person {
                account: AccountId::from("account_ada"),
                name: "Ada Lovelace".to_owned(),
                email: EmailAddress::new("ada@example.com").expect("an address is fine"),
            },
        )
        .await
        .expect("remembering should succeed");
    served
        .notifications
        .remember_project_name(None, "project_1", "Shared", Version::of(1))
        .await
        .expect("remembering should succeed");

    // then: bo's list holds it with what it is about and those names
    assert_eq!(
        listed(&served.as_account("account_bo")).await,
        vec![NoticeDTO {
            id: notice.to_string(),
            version: 2,
            noted_at: "2023-11-14T22:13:20Z".to_owned(),
            about: AboutDTO::RoleChanged {
                project: "project_1".to_owned(),
                role: "author".to_owned(),
                by: Some("account_ada".to_owned()),
            },
            names: BTreeMap::from([
                ("account_ada".to_owned(), "Ada Lovelace".to_owned()),
                ("project_1".to_owned(), "Shared".to_owned()),
            ]),
        }]
    );
    // and: nobody else's holds anything
    for nobody in [
        served.as_account("account_cy"),
        served.as_agent(Agent::Local),
    ] {
        assert!(listed(&nobody).await.is_empty());
    }
}

#[tokio::test]
async fn a_mention_is_listed_with_the_comment_and_who_wrote_it_by_name() {
    // given: bo mentioned by ada in a comment in project 1, ada known by name
    let served = a_workbench();
    let notice = served
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            About::Mentioned {
                project: ProjectLink::from("project_1"),
                feedback: FeedbackLink::from("feedback_1"),
                by: AccountId::from("account_ada"),
                as_guest_in: None,
                quote: None,
            },
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
    served.catalogued(&notice).await;
    served
        .notifications
        .remember_person(
            None,
            &Person {
                account: AccountId::from("account_ada"),
                name: "Ada Lovelace".to_owned(),
                email: EmailAddress::new("ada@example.com").expect("an address is fine"),
            },
        )
        .await
        .expect("remembering should succeed");

    // then: bo's list holds it with the comment and ada's name
    let listed = listed(&served.as_account("account_bo")).await;
    assert_eq!(
        listed[0].about,
        AboutDTO::Mentioned {
            project: "project_1".to_owned(),
            feedback: "feedback_1".to_owned(),
            by: "account_ada".to_owned(),
            subject: None,
        }
    );
    assert_eq!(
        listed[0].names,
        BTreeMap::from([("account_ada".to_owned(), "Ada Lovelace".to_owned())])
    );
}

#[tokio::test]
async fn a_notice_that_could_not_be_delivered_comes_by_the_bell_whatever_one_chose() {
    // given: ada, who chose to hear nothing of what is shared
    let served = a_workbench();
    served
        .notifications
        .choose_channels(
            NoticeKind::SharedWithYou,
            Channels::new(),
            &Agent::Account(AccountId::from("account_ada")),
        )
        .await
        .expect("choosing should succeed");

    // when: she is noted that what she shared with tomas could not be delivered
    let notice = served
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_ada")),
            About::NotDelivered {
                to: Undelivered::Address(
                    EmailAddress::new("tomas@example.net").expect("an address is fine"),
                ),
                about: Box::new(About::SharedWithYou {
                    project: ProjectLink::from("project_1"),
                    shared: Shared {
                        what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                        name: "Draft".to_owned(),
                        open_until: None,
                    },
                    invitation: GuestInvitationLink::from("guest_invitation_1"),
                    token: "token_for_tomas".to_owned(),
                    forget_token: Some("forget_token".to_owned()),
                    asks_password: false,
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                }),
            },
        )
        .await
        .expect("noting should succeed")
        .expect("it comes by the bell");
    served.catalogued(&notice).await;

    // then: her bell lists it, telling where it was to go and what it was about
    let listed = listed(&served.as_account("account_ada")).await;
    assert_eq!(
        listed[0].about,
        AboutDTO::NotDelivered {
            to: Some("tomas@example.net".to_owned()),
            to_account: None,
            about: Box::new(AboutDTO::SharedWithYou {
                project: "project_1".to_owned(),
                shared: SharedDTO::ReadingCopy("reading_copy_1".to_owned()),
                invitation: "guest_invitation_1".to_owned(),
                token: "token_for_tomas".to_owned(),
                by: Some("account_ada".to_owned()),
            }),
        }
    );
}

#[tokio::test]
async fn an_invitation_into_the_instance_that_could_not_be_delivered_is_listed_in_no_project() {
    // given: ada, noted that her invitation of mia into the instance could not be delivered
    let served = a_workbench();
    let notice = served
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_ada")),
            About::NotDelivered {
                to: Undelivered::Address(
                    EmailAddress::new("mia@example.org").expect("an address is fine"),
                ),
                about: Box::new(About::Invited {
                    into: InvitedInto::Instance,
                    invitation: InvitationLink::from("invitation_1"),
                    token: "token_for_mia".to_owned(),
                    by: Some(AccountId::from("account_ada")),
                    for_account: false,
                }),
            },
        )
        .await
        .expect("noting should succeed")
        .expect("it comes by the bell");
    served.catalogued(&notice).await;

    // then: her bell lists it, telling into what, without the token
    let listed = listed(&served.as_account("account_ada")).await;
    assert_eq!(
        listed[0].about,
        AboutDTO::NotDelivered {
            to: Some("mia@example.org".to_owned()),
            to_account: None,
            about: Box::new(AboutDTO::Invited {
                into: InvitedIntoDTO::Instance,
                invitation: "invitation_1".to_owned(),
                by: Some("account_ada".to_owned()),
            }),
        }
    );
}

#[tokio::test]
async fn a_copy_shared_is_listed_with_the_token_of_its_link_and_who_shares_it_by_name() {
    // given: a copy of project 1 shared with bo by ada, ada known by name
    let served = a_workbench();
    let notice = served
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            About::SharedWithYou {
                project: ProjectLink::from("project_1"),
                shared: Shared {
                    what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                    name: "Draft".to_owned(),
                    open_until: None,
                },
                invitation: GuestInvitationLink::from("guest_invitation_1"),
                token: "token_for_bo".to_owned(),
                forget_token: Some("forget_token".to_owned()),
                asks_password: false,
                by: Some(AccountId::from("account_ada")),
                for_account: false,
            },
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
    served.catalogued(&notice).await;
    served
        .notifications
        .remember_person(
            None,
            &Person {
                account: AccountId::from("account_ada"),
                name: "Ada Lovelace".to_owned(),
                email: EmailAddress::new("ada@example.com").expect("an address is fine"),
            },
        )
        .await
        .expect("remembering should succeed");

    // then: bo's list holds it with the link's token and ada's name, never her address
    let listed = listed(&served.as_account("account_bo")).await;
    assert_eq!(
        listed[0].about,
        AboutDTO::SharedWithYou {
            project: "project_1".to_owned(),
            shared: SharedDTO::ReadingCopy("reading_copy_1".to_owned()),
            invitation: "guest_invitation_1".to_owned(),
            token: "token_for_bo".to_owned(),
            by: Some("account_ada".to_owned()),
        }
    );
    assert_eq!(
        listed[0].names,
        BTreeMap::from([("account_ada".to_owned(), "Ada Lovelace".to_owned())])
    );
}

#[tokio::test]
async fn ones_own_notice_is_dismissed_and_listed_no_more() {
    // given: a listed notice for bo
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Reader, None).await;
    let bo_s = served.as_account("account_bo");

    // when: bo dismisses it twice
    bo_s.post(&format!("/notifications/{notice}/dismissed"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    bo_s.post(&format!("/notifications/{notice}/dismissed"))
        .await
        .assert_status(StatusCode::NO_CONTENT);
    served.catalogued(&notice).await;

    // then: it is listed no more
    assert!(listed(&bo_s).await.is_empty());
}

#[tokio::test]
async fn the_notice_of_another_or_none_at_all_is_not_there_to_dismiss() {
    // given: a listed notice for bo
    let served = a_workbench();
    let notice = served
        .a_listed_notice_for_bo(Role::Owner, Some("account_ada"))
        .await;

    // when: another dismisses it, or bo dismisses a notice nobody noted or no notice at all
    for (server, path) in [
        (
            served.as_account("account_cy"),
            format!("/notifications/{notice}/dismissed"),
        ),
        (
            served.as_account("account_bo"),
            format!(
                "/notifications/{}/dismissed",
                NoticeId::generate(OffsetDateTime::UNIX_EPOCH)
            ),
        ),
        (
            served.as_account("account_bo"),
            "/notifications/no-notice/dismissed".to_owned(),
        ),
    ] {
        let answered = server.post(&path).await;
        // then: it is not there
        answered.assert_status(StatusCode::NOT_FOUND);
        assert_eq!(answered.json::<Value>()["type"], "not-found");
    }
    // and: bo's notice stands as it was, naming nobody it does not know
    let still = listed(&served.as_account("account_bo")).await;
    assert_eq!(
        still[0].about,
        AboutDTO::RoleChanged {
            project: "project_1".to_owned(),
            role: "owner".to_owned(),
            by: Some("account_ada".to_owned()),
        },
        "still there, and still Bo's"
    );
    assert!(
        still[0].names.is_empty(),
        "nobody and no project known by name is named"
    );
}

#[tokio::test]
async fn a_notice_dismissed_from_the_version_its_owner_saw_is_dismissed() {
    // given: a listed notice for bo, noted and delivered to his bell
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Reader, None).await;

    // when: bo dismisses it from that version
    served
        .as_account("account_bo")
        .post(&format!("/notifications/{notice}/dismissed"))
        .add_header("if-match", "\"2\"")
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is dismissed at the next version
    assert_eq!(served.standing_of(&notice).await, (true, Version::of(3)));
}

#[tokio::test]
async fn a_notice_dismissed_from_a_version_it_has_moved_past_is_refused_and_changes_nothing() {
    // given: a notice bo dismissed already, elsewhere
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Reader, None).await;
    let bo_s = served.as_account("account_bo");
    bo_s.post(&format!("/notifications/{notice}/dismissed"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // when: bo dismisses it from the version it saw first
    let answered = bo_s
        .post(&format!("/notifications/{notice}/dismissed"))
        .add_header("if-match", "\"2\"")
        .await;

    // then: it is refused as outdated
    answered.assert_status(StatusCode::PRECONDITION_FAILED);
    assert_eq!(answered.json::<Value>()["type"], "outdated");
    // and: the notice stays as it was
    assert_eq!(served.standing_of(&notice).await, (true, Version::of(3)));
}

#[tokio::test]
async fn a_notice_dismissed_without_a_version_is_dismissed_whatever_it_stands_at() {
    // given: a listed notice for bo
    let served = a_workbench();
    let notice = served.a_listed_notice_for_bo(Role::Reader, None).await;

    // when: bo dismisses it naming no version
    served
        .as_account("account_bo")
        .post(&format!("/notifications/{notice}/dismissed"))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is dismissed
    assert_eq!(served.standing_of(&notice).await, (true, Version::of(3)));
}

#[tokio::test]
async fn a_new_account_hears_of_mentions_feedback_and_what_is_shared_by_both_invitations_by_mail_roles_by_bell()
 {
    // given: bo signed in
    let bo_s = a_workbench().as_account("account_bo");

    // when: bo asks for their notification settings
    let answered = bo_s.get("/notifications/settings").await;

    // then: each kind has the channels a new account starts with
    answered.assert_status_ok();
    let setting = |kind: &str, channels: Vec<ChannelDTO>| NotificationSettingDTO {
        kind: kind.to_owned(),
        channels,
    };
    assert_eq!(
        answered.json::<NotificationSettingsDTO>().settings,
        vec![
            setting("mentioned", vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting("feedback-given", vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting("replied", vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting("shared-with-you", vec![ChannelDTO::Bell, ChannelDTO::Mail]),
            setting("invited-to-project", vec![ChannelDTO::Mail]),
            setting("role-changed", vec![ChannelDTO::Bell]),
        ]
    );
}

async fn channels_of(server: &TestServer) -> Vec<(String, Vec<ChannelDTO>)> {
    let answered = server.get("/notifications/settings").await;
    answered.assert_status_ok();

    answered
        .json::<NotificationSettingsDTO>()
        .settings
        .into_iter()
        .map(|setting| (setting.kind, setting.channels))
        .collect()
}

async fn chosen(server: &TestServer, kind: &str, channels: Vec<ChannelDTO>) -> StatusCode {
    server
        .put(&format!("/notifications/settings/{kind}"))
        .json(&ChooseChannelsRequest { channels })
        .await
        .status_code()
}

#[tokio::test]
async fn channels_chosen_for_a_kind_are_kept_for_ones_own_account_alone() {
    // given: bo and cy signed in
    let served = a_workbench();
    let (bo_s, cy_s) = (
        served.as_account("account_bo"),
        served.as_account("account_cy"),
    );

    // when: bo chooses mail for changed roles, and no channel for mentions, mail named twice
    assert_eq!(
        chosen(
            &bo_s,
            "role-changed",
            vec![ChannelDTO::Mail, ChannelDTO::Mail]
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        chosen(&bo_s, "mentioned", Vec::new()).await,
        StatusCode::NO_CONTENT
    );

    // then: bo hears of changed roles by mail once, of mentions not at all, and of the rest as he started
    assert_eq!(
        channels_of(&bo_s).await,
        vec![
            ("mentioned".to_owned(), Vec::new()),
            (
                "feedback-given".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            (
                "replied".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            (
                "shared-with-you".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            ("invited-to-project".to_owned(), vec![ChannelDTO::Mail]),
            ("role-changed".to_owned(), vec![ChannelDTO::Mail]),
        ]
    );
    // and: cy hears of everything as she started
    assert_eq!(
        channels_of(&cy_s).await,
        vec![
            (
                "mentioned".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            (
                "feedback-given".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            (
                "replied".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            (
                "shared-with-you".to_owned(),
                vec![ChannelDTO::Bell, ChannelDTO::Mail]
            ),
            ("invited-to-project".to_owned(), vec![ChannelDTO::Mail]),
            ("role-changed".to_owned(), vec![ChannelDTO::Bell]),
        ]
    );
}

#[tokio::test]
async fn an_invitation_into_a_project_is_chosen_to_be_mailed_or_not_but_never_for_the_bell() {
    // given: bo signed in
    let bo_s = a_workbench().as_account("account_bo");

    // when: bo chooses the bell for invitations
    let by_bell = bo_s
        .put("/notifications/settings/invited-to-project")
        .json(&ChooseChannelsRequest {
            channels: vec![ChannelDTO::Bell, ChannelDTO::Mail],
        })
        .await;

    // then: it is refused, as an invitation waits in the bell anyway
    by_bell.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        by_bell.json::<Value>()["type"],
        refused::CHANNEL_NOT_OFFERED
    );

    // when: bo chooses not to have them mailed
    let unmailed = chosen(&bo_s, "invited-to-project", Vec::new()).await;

    // then: that is kept
    assert_eq!(unmailed, StatusCode::NO_CONTENT);
    assert!(
        channels_of(&bo_s)
            .await
            .contains(&("invited-to-project".to_owned(), Vec::new()))
    );
}

#[tokio::test]
async fn channels_are_chosen_for_no_kind_there_is_not_and_by_nobody_but_an_account() {
    // given: bo signed in, and the local agent
    let served = a_workbench();
    let (bo_s, local) = (
        served.as_account("account_bo"),
        served.as_agent(Agent::Local),
    );

    // when: bo chooses mail for a kind of notice there is not
    let unknown = chosen(&bo_s, "smoke-signals", vec![ChannelDTO::Mail]).await;

    // then: there is no such kind
    assert_eq!(unknown, StatusCode::NOT_FOUND);

    // when: the local agent asks for settings, and chooses some
    let asked = local.get("/notifications/settings").await;
    let chose = chosen(&local, "mentioned", vec![ChannelDTO::Mail]).await;

    // then: there are none for it
    asked.assert_status(StatusCode::NOT_FOUND);
    assert_eq!(chose, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn open_notices_are_asked_for_by_a_channel_and_only_so() {
    // given: a changed role for bo, which reaches him by the bell alone as he started
    let served = a_workbench();
    served.a_listed_notice_for_bo(Role::Author, None).await;
    let bo_s = served.as_account("account_bo");

    // when: bo asks for his open notices by the bell, and by mail
    let by_bell = bo_s.get("/notifications?channel=bell").await;
    let by_mail = bo_s.get("/notifications?channel=mail").await;

    // then: the bell holds it, mail nothing
    assert_eq!(by_bell.json::<OpenNoticesResponse>().notices.len(), 1);
    assert!(by_mail.json::<OpenNoticesResponse>().notices.is_empty());

    // when: he asks by no channel, and by one there is not
    let by_none = bo_s.get("/notifications").await;
    let by_smoke = bo_s.get("/notifications?channel=smoke-signals").await;

    // then: neither is understood
    by_none.assert_status(StatusCode::BAD_REQUEST);
    by_smoke.assert_status(StatusCode::BAD_REQUEST);
}
