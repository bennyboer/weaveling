use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent};
use guests_contract::{FORGOTTEN, GuestMentionToldDTO, MENTION_TOLD, SubjectDTO, context};
use mailing::{Mail, Mailer, Unsent};
use messaging::{Message, RoutingKey};
use notifications_core::{
    About, CLAIMS_HELD_AT_MOST, Channel, FeedbackLink, GuestInvitationLink, NotificationsCore,
    Person, ProjectLink, ReadingCopyLink, Recipient, Sharable, Shared, Subject, Undelivered,
};
use serde_json::json;
use speech::Language;
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;

use crate::wiring::{
    Wired, a_message, a_workbench, a_workbench_mailing_nothing, a_workbench_mailing_through,
};

fn priya_mentioned() -> Message {
    Message::opening(
        RoutingKey::parse(MENTION_TOLD).expect("a declared key"),
        json!(GuestMentionToldDTO {
            guest: "guest_priya".to_owned(),
            email: "priya@example.org".to_owned(),
            token: "guest_priya.secret".to_owned(),
            feedback: "feedback_1".to_owned(),
            project: "project_1".to_owned(),
            subject: SubjectDTO::ReadingCopy("copy_1".to_owned()),
            subject_name: "Chapters 1–3".to_owned(),
            mentioned_by: Some("account_ada".to_owned()),
            language: Some("en".to_owned()),
            quote: None,
        }),
        OffsetDateTime::UNIX_EPOCH,
    )
}

fn priya_forgotten() -> Message {
    a_message(
        FORGOTTEN,
        ("guest", "guest_priya"),
        3,
        json!({
            "event": { "version": 0, "name": "FORGOTTEN" },
            "context": { context::SUBJECT: "reading-copy:copy_1" },
        }),
    )
}

fn address_of_lena() -> EmailAddress {
    EmailAddress::new("lena@example.org").expect("an address is fine")
}

fn shared_with_lena() -> About {
    About::SharedWithYou {
        project: ProjectLink::from("project_1"),
        shared: Shared {
            what: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            name: "Chapters 1–3".to_owned(),
            open_until: None,
        },
        invitation: GuestInvitationLink::from("guest_invitation_1"),
        token: "invitation_token".to_owned(),
        forget_token: Some("forget_token".to_owned()),
        asks_password: false,
        by: Some(AccountId::from("account_ada")),
        for_account: false,
    }
}

async fn shared_with_the_address_of_lena(wired: &Wired) {
    wired
        .notifications
        .note(
            None,
            Recipient::Address {
                email: address_of_lena(),
                language: Language::English,
            },
            shared_with_lena(),
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
}

async fn bell_of(wired: &Wired, account: &str) -> Vec<About> {
    wired
        .notifications
        .open_for(&Agent::Account(AccountId::from(account)), Channel::Bell)
        .await
        .expect("listing should succeed")
        .into_iter()
        .map(|summary| summary.about)
        .collect()
}

#[tokio::test]
async fn a_notice_for_a_bare_address_is_forgotten_once_its_mail_went_out() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;

    // when: a guest without an account is mentioned, and all that follows is heard
    wired.hearing(&priya_mentioned()).await;
    wired.settled().await;

    // then: the mail went out to the address the guest left
    assert_eq!(wired.mailbox.sent_to("priya@example.org").len(), 1);
    // and: nothing is kept of the notice, neither its events nor the message telling it was noted
    let noticed = wired.noted().await;
    assert_eq!(noticed.len(), 1);
    assert!(
        !wired.keeps_events_of(&noticed[0]).await,
        "the address and the token that signs the guest in are of no use once the mail went out"
    );
    assert_eq!(wired.kept_noted(), 0);
}

#[tokio::test]
async fn a_notice_for_a_bare_address_not_delivered_is_forgotten_and_its_sharer_told_without_its_tokens()
 {
    // given: the feature as wired on an instance that mails nothing
    let wired = a_workbench_mailing_nothing().await;

    // when: ada shares a copy with lena's bare address, and all that follows is heard
    shared_with_the_address_of_lena(&wired).await;
    wired.settled().await;

    // then: the notice for the address is forgotten, and ada's alone is kept
    let noticed = wired.noted().await;
    assert_eq!(noticed.len(), 2);
    assert!(!wired.keeps_events_of(&noticed[0]).await);
    assert!(wired.keeps_events_of(&noticed[1]).await);
    assert_eq!(wired.kept_noted(), 1);
    // and: ada is told the address it did not reach, without the link's tokens
    let About::NotDelivered { to, about } = &bell_of(&wired, "account_ada").await[0] else {
        panic!("ada is told that the copy shared did not reach lena");
    };
    assert_eq!(to, &Undelivered::Address(address_of_lena()));
    let About::SharedWithYou {
        token,
        forget_token,
        ..
    } = about.as_ref()
    else {
        panic!("it tells what did not reach her");
    };
    assert!(
        token.is_empty() && forget_token.is_none(),
        "telling the sharer of what did not reach an address needs no way into the link"
    );
}

#[tokio::test]
async fn the_notices_of_a_forgotten_guest_go_with_what_they_published() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;
    // and: a guest without an account mentioned, the notice listed but its mail not yet sent
    wired.hearing(&priya_mentioned()).await;
    let noticed = wired.noted().await;
    for message in wired.published_messages().await {
        wired.hearing_by("catalogue-notice", &message).await;
    }
    assert_eq!(wired.kept_noted(), 1);

    // when: the guest asks to be forgotten
    wired.hearing(&priya_forgotten()).await;

    // then: nothing is kept of the notice
    assert!(!wired.keeps_events_of(&noticed[0]).await);
    assert_eq!(wired.kept_noted(), 0);
    // and: once all that was told is heard, no mail goes out
    wired.settled().await;
    assert!(
        wired.mailbox.sent_to("priya@example.org").is_empty(),
        "a guest forgotten is mailed nothing more"
    );
}

#[tokio::test]
async fn a_guest_forgotten_before_their_mention_is_heard_is_noted_nothing() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;
    // and: a guest without an account who asked to be forgotten
    wired.hearing(&priya_forgotten()).await;

    // when: their mention is heard late, and all that follows
    wired.hearing(&priya_mentioned()).await;
    wired.settled().await;

    // then: nothing is noted for them, and nothing is mailed
    assert!(wired.noted().await.is_empty());
    assert!(wired.mailbox.sent_to("priya@example.org").is_empty());
}

#[tokio::test]
async fn a_notice_noted_before_its_guest_was_forgotten_but_not_listed_yet_goes_once_it_is() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;
    // and: a guest without an account mentioned, the notice noted but neither listed nor mailed yet
    wired.hearing(&priya_mentioned()).await;
    let noticed = wired.noted().await;

    // when: the guest asks to be forgotten, before the notice is listed
    wired.hearing(&priya_forgotten()).await;
    // and: all that was told is heard
    wired.settled().await;

    // then: nothing is kept of the notice
    assert!(!wired.keeps_events_of(&noticed[0]).await);
    // and: no mail goes out to the guest who asked to be forgotten
    assert!(wired.mailbox.sent_to("priya@example.org").is_empty());
}

#[tokio::test]
async fn a_notice_whose_guest_was_forgotten_is_not_mailed_even_before_it_is_listed() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;
    // and: a guest without an account mentioned, then forgotten before the notice is listed
    wired.hearing(&priya_mentioned()).await;
    wired.hearing(&priya_forgotten()).await;

    // when: the mailing hears the notice was noted before the listing does
    for message in wired.published_messages().await {
        wired.hearing_by("mail-notice", &message).await;
    }

    // then: no mail goes out to the guest who asked to be forgotten
    assert!(wired.mailbox.sent_to("priya@example.org").is_empty());
}

#[tokio::test]
async fn an_invitation_of_guests_ended_before_it_is_heard_of_is_noted_nothing() {
    // given: the feature as wired, mailing
    let wired = a_workbench().await;
    // and: the invitation of guests lena would be told of, ended already
    wired
        .notifications
        .forget_notices_about(
            None,
            &Subject::GuestInvitation(GuestInvitationLink::from("guest_invitation_1")),
        )
        .await
        .expect("forgetting should succeed");

    // when: it is shared with lena's address late
    let noted = wired
        .notifications
        .note(
            None,
            Recipient::Address {
                email: address_of_lena(),
                language: Language::English,
            },
            shared_with_lena(),
        )
        .await
        .expect("noting should succeed");
    wired.settled().await;

    // then: nothing is noted, and nothing is mailed
    assert_eq!(noted, None);
    assert!(wired.mailbox.sent_to("lena@example.org").is_empty());
}

#[tokio::test]
async fn a_role_changed_is_heard_through_the_wired_listeners_and_leaves_the_bell_with_its_project()
{
    // given: the feature as wired
    let wired = a_workbench().await;

    // when: bo's role in a project is changed by ada, and all that follows is heard
    wired
        .hearing(&a_message(
            members_contract::ROLE_CHANGED,
            ("members", "project_1"),
            4,
            json!({
                "event": { "version": 0, "name": "ROLE_CHANGED", "account": "account_bo", "to": "author" },
            }),
        ))
        .await;
    wired.settled().await;

    // then: bo finds it in the bell
    assert_eq!(bell_of(&wired, "account_bo").await.len(), 1);

    // when: the project is deleted
    wired
        .hearing(&a_message(
            projects_contract::DELETED,
            ("project", "project_1"),
            2,
            json!({ "event": { "version": 0, "name": "DELETED" } }),
        ))
        .await;
    wired.settled().await;

    // then: it leaves the bell
    assert!(bell_of(&wired, "account_bo").await.is_empty());
}

/// A mailer whose first mail never goes out, as a sender that stops while it sends.
/// It tells when that mail was handed to it. Every later mail goes out.
struct StoppingOnce {
    stopped: AtomicBool,
    handed: Arc<Notify>,
}

#[async_trait]
impl Mailer for StoppingOnce {
    async fn send(&self, _mail: Mail) -> Result<(), Unsent> {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            self.handed.notify_one();
            std::future::pending::<()>().await;
        }

        Ok(())
    }
}

/// A mailer that sends slowly: while it sends, so much time passes that its claim is taken for stopped,
/// and the claims held too long are recorded. Then it fails.
struct FailingTooLate {
    meanwhile: Mutex<Option<(NotificationsCore, Arc<FixedClock>)>>,
}

#[async_trait]
impl Mailer for FailingTooLate {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        let meanwhile = self.meanwhile.lock().expect("never poisoned").take();
        if let Some((notifications, clock)) = meanwhile {
            clock.set(clock::at(1_700_000_000) + CLAIMS_HELD_AT_MOST + Duration::MINUTE);
            notifications
                .record_claims_held_too_long(10)
                .await
                .expect("recording should succeed");
        }

        Err(Unsent {
            to: mail.to,
            because: "the mail server gave up".to_owned(),
        })
    }
}

#[tokio::test]
async fn a_mail_whose_sender_stopped_after_claiming_it_is_recorded_not_delivered_once_held_too_long()
 {
    // given: ada shares a copy with lena's bare address
    let handed = Arc::new(Notify::new());
    let wired = a_workbench_mailing_through(Arc::new(StoppingOnce {
        stopped: AtomicBool::new(false),
        handed: handed.clone(),
    }))
    .await;
    shared_with_the_address_of_lena(&wired).await;
    let lena = wired.noted().await[0];
    // and: its sender stops after claiming its mail
    let notifications = wired.notifications.clone();
    let sending = tokio::spawn(async move { notifications.deliver_by_mail(&lena).await });
    handed.notified().await;
    sending.abort();

    // when: half an hour passes, and the claims held too long are recorded
    wired
        .clock
        .set(clock::at(1_700_000_000) + Duration::minutes(30));
    let early = wired
        .notifications
        .record_claims_held_too_long(10)
        .await
        .expect("recording should succeed");
    // then: none is
    assert_eq!(early, 0, "the sender may still be sending");

    // when: more than an hour has passed, and they are recorded again
    wired
        .clock
        .set(clock::at(1_700_000_000) + CLAIMS_HELD_AT_MOST + Duration::MINUTE);
    let recorded = wired
        .notifications
        .record_claims_held_too_long(10)
        .await
        .expect("recording should succeed");
    wired.settled().await;

    // then: lena's claim is recorded
    assert_eq!(recorded, 1);
    // and: her notice is forgotten, as one whose mail failed
    assert!(!wired.keeps_events_of(&lena).await);
    // and: ada is told it did not reach lena
    let About::NotDelivered { to, .. } = &bell_of(&wired, "account_ada").await[0] else {
        panic!("ada is told that the copy shared did not reach lena");
    };
    assert_eq!(to, &Undelivered::Address(address_of_lena()));
    // and: asked again, nothing is left to record
    assert_eq!(
        wired
            .notifications
            .record_claims_held_too_long(10)
            .await
            .expect("recording should succeed"),
        0
    );
}

#[tokio::test]
async fn a_sender_recording_after_its_claim_was_taken_for_stopped_tells_nobody_again() {
    // given: ada shares a copy with lena's bare address, mailed by a sender that fails too late
    let slow = Arc::new(FailingTooLate {
        meanwhile: Mutex::new(None),
    });
    let wired = a_workbench_mailing_through(slow.clone()).await;
    *slow.meanwhile.lock().expect("never poisoned") =
        Some((wired.notifications.clone(), wired.clock.clone()));
    shared_with_the_address_of_lena(&wired).await;
    let lena = wired.noted().await[0];

    // when: the slow sender mails it, its claim recorded meanwhile, and records it failed after all
    let told = wired
        .notifications
        .deliver_by_mail(&lena)
        .await
        .expect("recording late should be no failure");
    wired.settled().await;

    // then: the late record tells nobody
    assert_eq!(told, None);
    // and: ada is told once that it did not reach lena
    let told_ada: Vec<About> = bell_of(&wired, "account_ada")
        .await
        .into_iter()
        .filter(|about| matches!(about, About::NotDelivered { .. }))
        .collect();
    assert_eq!(told_ada.len(), 1);
}

#[tokio::test]
async fn a_mail_recorded_leaves_no_claim_behind_to_be_recorded_again() {
    // given: a mention of bo, an account with an address, mailed
    let wired = a_workbench().await;
    wired
        .notifications
        .remember_person(
            None,
            &Person {
                account: AccountId::from("account_bo"),
                name: "Bo".to_owned(),
                email: EmailAddress::new("bo@example.org").expect("an address is fine"),
            },
        )
        .await
        .expect("remembering should succeed");
    let notice = wired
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
        .expect("it reaches bo by some channel");
    wired
        .notifications
        .deliver_by_mail(&notice)
        .await
        .expect("mailing should succeed");

    // when: more than an hour passes, and the claims held too long are recorded
    wired
        .clock
        .set(clock::at(1_700_000_000) + CLAIMS_HELD_AT_MOST + Duration::MINUTE);
    let recorded = wired
        .notifications
        .record_claims_held_too_long(10)
        .await
        .expect("recording should succeed");

    // then: there is none
    assert_eq!(recorded, 0, "its claim went with its record");
    assert_eq!(wired.mailbox.sent_to("bo@example.org").len(), 1);
}
