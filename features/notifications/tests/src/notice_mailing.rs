use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use clock::FixedClock;
use email::EmailAddress;
use eventsourcing::InMemoryEventStore;
use eventsourcing::{AccountId, Agent, Version};
use inbox::{Hearing, InMemoryInbox};
use limits::{InMemoryThrottles, RateLimit, RateLimiter};
use mailing::{FakeMailbox, Mail, Mailer, Unsent};
use messaging::Listener;
use notifications_catalog::{InMemoryKnownBlocks, InMemoryNoticeCatalog};
use notifications_contract::NOTED;
use notifications_core::{
    About, AccountLanguages, AccountParts, AccountsError, AddressDigest, AddressKey, Block,
    BlockLink, BlockedBy, BlockedFrom, BlockedSubject, Channel, FeedbackLink, GuestInvitationLink,
    GuestLink, HearsBlocks, InMemoryAccountPeople, NOTICES_TO_AN_ADDRESS_ALLOWED, NoticeId,
    NoticeMailing, NotificationStores, NotificationsCore, NotificationsError, Person, ProjectLink,
    ReadingCopyLink, Recipient, Role, Sharable, Shared, SpokenLanguage, Undelivered,
    UnsubscribeToken,
};
use notifications_core::{InMemoryKnownProjects, ProjectParts};
use notifications_messaging::MailNoticeListener;
use serde_json::json;
use speech::Language;
use time::OffsetDateTime;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transaction};

const BO: &str = "bo@example.org";

struct Mailing {
    mailbox: Arc<FakeMailbox>,
    notifications: NotificationsCore,
    key: AddressKey,
}

fn unmailing() -> NotificationsCore {
    crate::notice_mailing::unmailing_under(AddressKey::drawn())
}

fn unmailing_under(key: AddressKey) -> NotificationsCore {
    let tombstones = InMemoryTombstones::new();
    NotificationsCore::new(
        NotificationStores {
            notice_store: Arc::new(InMemoryEventStore::new()),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
            tombstones: Arc::new(tombstones.clone()),
        },
        Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        key,
    )
}

fn a_limiter() -> RateLimiter {
    RateLimiter::new(
        "mail",
        RateLimit::hourly(10),
        Arc::new(InMemoryThrottles::default()),
    )
}

async fn a_limiter_used_up() -> RateLimiter {
    let limiter = a_limiter().allowing(RateLimit::hourly(1));
    limiter
        .admit(OffsetDateTime::UNIX_EPOCH)
        .await
        .expect("the limiter should be asked");

    limiter
}

fn mailing_through(mailer: Arc<dyn Mailer>, mail_limiter: RateLimiter) -> NotificationsCore {
    unmailing().mailing_notices(NoticeMailing::through(
        mailer,
        "https://weaveling.example/",
        mail_limiter,
    ))
}

fn a_workbench() -> Mailing {
    let mailbox = Arc::new(FakeMailbox::default());
    let key = AddressKey::drawn();

    Mailing {
        notifications: crate::notice_mailing::unmailing_under(key.clone()).mailing_notices(
            NoticeMailing::through(mailbox.clone(), "https://weaveling.example/", a_limiter()),
        ),
        mailbox,
        key,
    }
}

/// Mail from the instance blocked, by whoever is told: an account, or an address by its digest.
async fn mail_blocked_by(mailing: &Mailing, by: BlockedBy) {
    mailing
        .notifications
        .remember_blocked(
            None,
            &BlockLink::from("block_mail"),
            &Block {
                by,
                subject: BlockedSubject::Instance,
                from: BlockedFrom::Mailing,
            },
            Version::of(1),
        )
        .await
        .expect("the block is remembered");
}

fn bos_digest(mailing: &Mailing) -> AddressDigest {
    AddressDigest::of(
        &EmailAddress::new(BO).expect("an address is fine"),
        &mailing.key,
    )
}

struct FailingMailer;

#[async_trait]
impl Mailer for FailingMailer {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        Err(Unsent {
            to: mail.to,
            because: "the mail server is down".to_owned(),
        })
    }
}

/// A mailer that, while it sends its first mail, has another sender mail the same notice.
struct SendingAlongside {
    mailbox: Arc<FakeMailbox>,
    alongside: Mutex<Option<(NotificationsCore, NoticeId)>>,
}

#[async_trait]
impl Mailer for SendingAlongside {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        let alongside = self.alongside.lock().expect("never poisoned").take();
        if let Some((other, notice)) = alongside {
            other
                .deliver_by_mail(&notice)
                .await
                .expect("the other sender should not fail");
        }

        self.mailbox.send(mail).await
    }
}

/// The languages accounts speak, read while another sender mails the same notice.
struct ReadAlongside {
    people: Arc<InMemoryAccountPeople>,
    alongside: Mutex<Option<(NotificationsCore, NoticeId)>>,
}

#[async_trait]
impl AccountLanguages for ReadAlongside {
    async fn language_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Option<Language>, AccountsError> {
        let alongside = self.alongside.lock().expect("never poisoned").take();
        if let Some((other, notice)) = alongside {
            other
                .deliver_by_mail(&notice)
                .await
                .expect("the other sender should not fail");
        }

        self.people.language_of(within, account).await
    }
}

fn bo() -> AccountId {
    AccountId::from("account_bo")
}

async fn bo_signed_up(notifications: &NotificationsCore) {
    notifications
        .remember_person(
            None,
            &Person {
                account: bo(),
                name: "Bo".to_owned(),
                email: EmailAddress::new(BO).expect("an address is fine"),
            },
        )
        .await
        .expect("remembering should succeed");
}

fn mentioned() -> About {
    About::Mentioned {
        project: ProjectLink::from("project_1"),
        feedback: FeedbackLink::from("feedback_1"),
        by: AccountId::from("account_ada"),
        as_guest_in: None,
        quote: None,
    }
}

async fn noted_for_bo(notifications: &NotificationsCore, about: About) -> NoticeId {
    notifications
        .note(None, Recipient::Account(bo()), about)
        .await
        .expect("noting should succeed")
        .expect("it reaches bo by some channel")
}

async fn mailed(notifications: &NotificationsCore, notice: &NoticeId) -> Option<NoticeId> {
    notifications
        .deliver_by_mail(notice)
        .await
        .expect("mailing should succeed")
}

fn shared_by(by: Option<&str>) -> About {
    About::SharedWithYou {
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
        by: by.map(AccountId::from),
        for_account: false,
    }
}

async fn noted_for_tomas(notifications: &NotificationsCore, about: About) -> NoticeId {
    notifications
        .note(
            None,
            Recipient::Address {
                email: tomas(),
                language: Language::English,
            },
            about,
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted")
}

fn tomas() -> EmailAddress {
    EmailAddress::new("tomas@example.net").expect("an address is fine")
}

async fn delivered_by_mail(notifications: &NotificationsCore, notice: &NoticeId) -> Option<bool> {
    notifications
        .read(&notice.to_string(), &Agent::Account(bo()))
        .await
        .expect("bo reads their own notice")
        .state
        .delivered_by(Channel::Mail)
}

#[tokio::test]
async fn a_notice_by_mail_is_mailed_to_the_address_of_its_account_and_recorded_as_delivered() {
    // given: bo signed up, and was mentioned
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;

    // when: the notice is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: bo got its mail, leading to the instance's address
    let sent = mailing.mailbox.sent_to(BO);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].subject, "Someone mentioned you in a project");
    assert!(
        sent[0]
            .body
            .contains("https://weaveling.example/projects/project_1/feedback/feedback_1")
    );
    // and: it is recorded as delivered by mail
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        Some(true)
    );
}

#[tokio::test]
async fn a_notice_heard_once_is_mailed_once_even_when_a_commit_loses_its_race_and_is_tried_again() {
    let tombstones = InMemoryTombstones::new();
    // given: bo signed up and mentioned, on transactions that may lose a race
    let mailbox = Arc::new(FakeMailbox::default());
    let transactions = Arc::new(InMemoryTransactions::new());
    let notifications = NotificationsCore::new(
        NotificationStores {
            notice_store: Arc::new(InMemoryEventStore::new()),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: transactions.clone(),
            catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
            accounts: AccountParts::of(Arc::new(InMemoryAccountPeople::new(tombstones.clone()))),
            projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
            tombstones: Arc::new(tombstones.clone()),
        },
        Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        AddressKey::drawn(),
    )
    .mailing_notices(NoticeMailing::through(
        mailbox.clone(),
        "https://weaveling.example/",
        a_limiter(),
    ));
    bo_signed_up(&notifications).await;
    let notice = noted_for_bo(&notifications, mentioned()).await;
    // and: the mail listener, hearing through the inbox as it is wired
    let mailing = Hearing::new(
        transactions.clone(),
        Arc::new(InMemoryInbox::new(Arc::new(FixedClock::new(
            OffsetDateTime::UNIX_EPOCH,
        )))),
    )
    .inboxed_effect(MailNoticeListener::new(notifications.clone()));

    // when: the notice is heard while the next commit loses its race
    transactions.lose_next_race();
    mailing
        .handle(&eventpublishing::published(
            NOTED,
            "notice",
            &notice.to_string(),
            1,
            json!({ "version": 0, "name": "NOTED" }),
            &Agent::System,
            OffsetDateTime::UNIX_EPOCH,
        ))
        .await
        .expect("hearing the notice should succeed");

    // then: bo got one mail, not one for each try
    assert_eq!(mailbox.sent_to(BO).len(), 1);
    // and: it is recorded as delivered by mail
    assert_eq!(delivered_by_mail(&notifications, &notice).await, Some(true));
}

#[tokio::test]
async fn a_notice_mail_goes_out_in_the_language_its_account_speaks() {
    // given: bo signed up, speaking German, and was mentioned
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    mailing
        .notifications
        .remember_language(
            None,
            &SpokenLanguage {
                account: bo(),
                version: Version::of(2),
                language: Language::German,
            },
        )
        .await
        .expect("remembering should succeed");
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;

    // when: the notice is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: bo's mail is in German
    let sent = mailing.mailbox.sent_to(BO);
    assert_eq!(
        sent[0].subject,
        "Jemand hat dich in einem Projekt erw\u{e4}hnt"
    );
    assert!(sent[0].html.contains("<html lang=\"de\">"));
}

#[tokio::test]
async fn a_notice_for_a_bare_address_goes_out_in_the_language_it_is_told() {
    // given: tomas, whose address belongs to no account, invited in German
    let mailing = a_workbench();
    let notice = mailing
        .notifications
        .note(
            None,
            Recipient::Address {
                email: tomas(),
                language: Language::German,
            },
            shared_by(None),
        )
        .await
        .expect("noting should succeed")
        .expect("a bare address is mailed");

    // when: the notice is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: his mail is in German
    let sent = mailing.mailbox.sent_to(tomas().as_str());
    assert_eq!(
        sent[0].subject,
        "Du bist eingeladen, \u{201e}Draft\u{201c} zu lesen"
    );
}

#[tokio::test]
async fn a_notice_for_a_bare_address_is_mailed_to_it_once() {
    // given: a mention noted for tomas's address, which belongs to no account
    let mailing = a_workbench();
    let notice = noted_for_tomas(&mailing.notifications, mentioned()).await;

    // when: it is mailed twice, as a message heard twice would
    let first = mailed(&mailing.notifications, &notice).await;
    let again = mailed(&mailing.notifications, &notice).await;

    // then: tomas got one mail
    assert_eq!(mailing.mailbox.sent_to("tomas@example.net").len(), 1);
    // and: nobody is told anything instead
    assert_eq!((first, again), (None, None));
}

#[tokio::test]
async fn a_notice_for_a_bare_address_that_cannot_go_out_is_told_by_the_bell_to_whoever_shared() {
    // given: a copy ada shared with tomas's address, on an instance whose mailer fails
    let notifications = mailing_through(Arc::new(FailingMailer), a_limiter());
    let notice = noted_for_tomas(&notifications, shared_by(Some("account_ada"))).await;

    // when: it is mailed
    let told = mailed(&notifications, &notice)
        .await
        .expect("ada is told instead");

    // then: ada has a notice by the bell that it could not be delivered to tomas
    let ada = Agent::Account(AccountId::from("account_ada"));
    let standing = notifications
        .read(&told.to_string(), &ada)
        .await
        .expect("ada reads her own notice");
    assert_eq!(
        standing.state.about(),
        &About::not_delivered(
            Undelivered::Address(tomas()),
            shared_by(Some("account_ada"))
        )
    );
    assert_eq!(standing.state.delivered_by(Channel::Bell), Some(true));
    assert_eq!(standing.state.delivered_by(Channel::Mail), None);
}

#[tokio::test]
async fn a_notice_for_a_bare_address_by_nobody_that_cannot_go_out_is_told_to_nobody() {
    // given: a copy shared with tomas's address by no account, on an instance that mails nothing
    let notifications = unmailing();
    let notice = noted_for_tomas(&notifications, shared_by(None)).await;

    // when: it is mailed
    let told = mailed(&notifications, &notice).await;

    // then: nobody is told instead
    assert_eq!(told, None);
}

#[tokio::test]
async fn a_mention_of_a_guest_that_cannot_go_out_is_told_to_nobody() {
    // given: ada's mention of a guest noted for tomas's address, on an instance whose mailer fails
    let notifications = mailing_through(Arc::new(FailingMailer), a_limiter());
    let notice = noted_for_tomas(
        &notifications,
        About::GuestMentioned {
            guest: GuestLink::from("guest_lena"),
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            subject_name: "Draft".to_owned(),
            token: "guest_tomas.secret".to_owned(),
            by: Some(AccountId::from("account_ada")),
            quote: None,
        },
    )
    .await;

    // when: it is mailed
    let told = mailed(&notifications, &notice).await;

    // then: nobody is told instead, as ada would learn the address the guest left
    assert_eq!(told, None);
}

#[tokio::test]
async fn a_notice_mailed_again_goes_out_once() {
    // given: a mention of bo, mailed
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;
    mailed(&mailing.notifications, &notice).await;

    // when: it is mailed again, as a message heard twice would
    mailed(&mailing.notifications, &notice).await;

    // then: bo got one mail
    assert_eq!(mailing.mailbox.sent_to(BO).len(), 1);
}

#[tokio::test]
async fn a_notice_mailed_by_two_senders_at_once_goes_out_once() {
    // given: a mention of bo
    let mailbox = Arc::new(FakeMailbox::default());
    let sending = Arc::new(SendingAlongside {
        mailbox: mailbox.clone(),
        alongside: Mutex::new(None),
    });
    let notifications = mailing_through(sending.clone(), a_limiter());
    bo_signed_up(&notifications).await;
    let notice = noted_for_bo(&notifications, mentioned()).await;
    // and: a second sender that mails it while the first is sending
    *sending.alongside.lock().expect("never poisoned") = Some((notifications.clone(), notice));

    // when: the first sender mails it
    mailed(&notifications, &notice).await;

    // then: bo got one mail
    assert_eq!(
        mailbox.sent_to(BO).len(),
        1,
        "the second sender finds the mail claimed and sends nothing"
    );
    // and: it is recorded as delivered by mail
    assert_eq!(delivered_by_mail(&notifications, &notice).await, Some(true));
}

#[tokio::test]
async fn of_two_senders_that_both_found_the_mail_awaiting_only_one_sends_it() {
    let tombstones = InMemoryTombstones::new();
    // given: a mention of bo
    let mailbox = Arc::new(FakeMailbox::default());
    let people = Arc::new(InMemoryAccountPeople::new(tombstones.clone()));
    let reading = Arc::new(ReadAlongside {
        people: people.clone(),
        alongside: Mutex::new(None),
    });
    let notifications = NotificationsCore::new(
        NotificationStores {
            notice_store: Arc::new(InMemoryEventStore::new()),
            settings_store: Arc::new(InMemoryEventStore::new()),
            transactions: Arc::new(InMemoryTransactions::new()),
            catalog: Arc::new(InMemoryNoticeCatalog::new(tombstones.clone())),
            accounts: AccountParts {
                languages: reading.clone(),
                ..AccountParts::of(people)
            },
            projects: ProjectParts::of(Arc::new(InMemoryKnownProjects::new(tombstones.clone()))),
            tombstones: Arc::new(tombstones.clone()),
        },
        Arc::new(InMemoryKnownBlocks::new(tombstones.clone())),
        Arc::new(FixedClock::new(OffsetDateTime::UNIX_EPOCH)),
        AddressKey::drawn(),
    )
    .mailing_notices(NoticeMailing::through(
        mailbox.clone(),
        "https://weaveling.example/",
        a_limiter(),
    ));
    bo_signed_up(&notifications).await;
    let notice = noted_for_bo(&notifications, mentioned()).await;
    // and: a second sender that mails it after the first found it awaiting, before it is sent
    *reading.alongside.lock().expect("never poisoned") = Some((notifications.clone(), notice));

    // when: the first sender mails it
    mailed(&notifications, &notice).await;

    // then: bo got one mail
    assert_eq!(
        mailbox.sent_to(BO).len(),
        1,
        "only the sender that got the claim sends"
    );
}

#[tokio::test]
async fn a_notice_by_the_bell_alone_is_not_mailed() {
    // given: a changed role, which comes by the bell alone
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let notice = noted_for_bo(
        &mailing.notifications,
        About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
            by: None,
        },
    )
    .await;

    // when: it is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: nothing is sent, nor recorded for mail
    assert!(mailing.mailbox.sent_to(BO).is_empty());
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        None
    );
}

#[tokio::test]
async fn something_shared_is_mailed_as_an_invitation_leading_to_its_link_and_to_forgetting() {
    // given: something shared with bo
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let notice = noted_for_bo(
        &mailing.notifications,
        About::SharedWithYou {
            project: ProjectLink::from("project_1"),
            shared: Shared {
                what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                name: "Draft".to_owned(),
                open_until: None,
            },
            invitation: GuestInvitationLink::from("guest_invitation_1"),
            token: "token_for_bo".to_owned(),
            forget_token: Some("forget_token_for_bo".to_owned()),
            asks_password: false,
            by: None,
            for_account: false,
        },
    )
    .await;

    // when: it is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: bo got an invitation leading to the link
    let sent = mailing.mailbox.sent_to(BO);
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].subject,
        "You are invited to read \u{201c}Draft\u{201d}"
    );
    assert!(sent[0].body.contains(
        "Start reading:
https://weaveling.example/shared#token_for_bo"
    ));
    // and: it leads to forgetting the invitation and bo's address
    assert!(sent[0].body.contains(
        "Forget this invitation and my address:
https://weaveling.example/guest/forget#forget_token_for_bo"
    ));
    // and: it is recorded as delivered by mail
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        Some(true)
    );
}

#[tokio::test]
async fn an_address_mailed_its_notices_of_the_hour_is_told_further_ones_by_the_bell_alone() {
    // given: bo signed up, on an instance with mail to spare
    let mailbox = Arc::new(FakeMailbox::default());
    let notifications = mailing_through(
        mailbox.clone(),
        RateLimiter::new(
            "mail",
            RateLimit::hourly(1_000),
            Arc::new(InMemoryThrottles::default()),
        ),
    );
    bo_signed_up(&notifications).await;

    // when: bo is mentioned once more than an address is mailed each hour
    let mut notices = Vec::new();
    for _ in 0..=NOTICES_TO_AN_ADDRESS_ALLOWED.most {
        let notice = noted_for_bo(&notifications, mentioned()).await;
        mailed(&notifications, &notice).await;
        notices.push(notice);
    }

    // then: bo was mailed as many as an address is each hour
    assert_eq!(
        mailbox.sent_to(BO).len(),
        NOTICES_TO_AN_ADDRESS_ALLOWED.most as usize
    );
    // and: the last is recorded as not delivered by mail
    let last = notices.last().expect("bo was mentioned");
    assert_eq!(delivered_by_mail(&notifications, last).await, Some(false));
    // and: another address is still mailed
    let shared = noted_for_tomas(&notifications, shared_by(None)).await;
    mailed(&notifications, &shared).await;
    assert_eq!(mailbox.sent_to("tomas@example.net").len(), 1);
}

#[tokio::test]
async fn a_notice_is_recorded_as_not_delivered_where_its_mail_cannot_go_out() {
    // given: an instance that mails nothing, one whose mailer fails, and one with no mail left this hour
    for notifications in [
        unmailing(),
        mailing_through(Arc::new(FailingMailer), a_limiter()),
        mailing_through(Arc::new(FakeMailbox::default()), a_limiter_used_up().await),
    ] {
        bo_signed_up(&notifications).await;
        let notice = noted_for_bo(&notifications, mentioned()).await;

        // when: a mention of bo is mailed
        mailed(&notifications, &notice).await;

        // then: it is recorded as not delivered by mail
        assert_eq!(
            delivered_by_mail(&notifications, &notice).await,
            Some(false)
        );
    }
}

#[tokio::test]
async fn a_notice_for_an_account_whose_address_is_not_heard_of_yet_is_refused_and_mailed_once_it_is()
 {
    // given: a mention of bo, whose address the notifications have not heard of yet
    let mailing = a_workbench();
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;

    // when: it is mailed
    let refused = mailing.notifications.deliver_by_mail(&notice).await;

    // then: it is refused, so it is offered again later, with nothing sent or recorded
    assert!(matches!(
        refused,
        Err(NotificationsError::AddressNotKnownYet)
    ));
    assert!(mailing.mailbox.sent_to(BO).is_empty());
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        None
    );

    // when: bo's address is heard of, and the notice offered again
    bo_signed_up(&mailing.notifications).await;
    mailed(&mailing.notifications, &notice).await;

    // then: bo gets its mail, recorded as delivered
    assert_eq!(mailing.mailbox.sent_to(BO).len(), 1);
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        Some(true)
    );
}

fn the_unsubscribe_token_in(mail: &Mail) -> UnsubscribeToken {
    let link = "https://weaveling.example/unsubscribe#";
    let at = mail
        .body
        .find(link)
        .expect("the mail ends with the unsubscribe line");

    UnsubscribeToken::presented(&mail.body[at + link.len()..])
}

#[tokio::test]
async fn a_notice_mail_ends_with_the_line_that_stops_every_mail() {
    // given: bo signed up, and was mentioned
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;

    // when: the notice is mailed
    mailed(&mailing.notifications, &notice).await;

    // then: it ends with the line that stops every mail from the instance
    let sent = mailing.mailbox.sent_to(BO);
    assert!(sent[0].body.contains(
        "No more mails from weaveling.example:
https://weaveling.example/unsubscribe#"
    ));
    // and: its link stands for bo's address, under the instance's key
    assert_eq!(
        the_unsubscribe_token_in(&sent[0]).digest(&mailing.key),
        Some(crate::notice_mailing::bos_digest(&mailing))
    );
    // and: a mail program unsubscribes with one click by the same token
    assert_eq!(
        sent[0].unsubscribe_link.as_deref(),
        Some(
            format!(
                "https://weaveling.example/api/blocks/unsubscribe?token={}",
                the_unsubscribe_token_in(&sent[0]).as_str()
            )
            .as_str()
        )
    );
}

#[tokio::test]
async fn an_address_that_unsubscribed_gets_no_notice_mail_until_it_resubscribes() {
    // given: bo signed up, mailed once, and his address blocking mail from the instance
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    let first = noted_for_bo(&mailing.notifications, mentioned()).await;
    mailed(&mailing.notifications, &first).await;
    crate::notice_mailing::mail_blocked_by(
        &mailing,
        BlockedBy::Address(crate::notice_mailing::bos_digest(&mailing)),
    )
    .await;

    // when: bo is mentioned again
    let second = noted_for_bo(&mailing.notifications, mentioned()).await;
    mailed(&mailing.notifications, &second).await;

    // then: no mail goes out, and the notice is recorded as not delivered by mail
    assert_eq!(mailing.mailbox.sent_to(BO).len(), 1);
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &second).await,
        Some(false)
    );

    // when: bo resubscribes, and is mentioned once more
    mailing
        .notifications
        .remember_lifted(None, &BlockLink::from("block_mail"), Version::of(2))
        .await
        .expect("the lift is remembered");
    let third = noted_for_bo(&mailing.notifications, mentioned()).await;
    mailed(&mailing.notifications, &third).await;

    // then: the mail goes out again
    assert_eq!(mailing.mailbox.sent_to(BO).len(), 2);
}

#[tokio::test]
async fn an_account_that_stopped_mail_from_the_instance_gets_no_notice_mail() {
    // given: bo signed up, and his account blocking mail from the instance, as when his address's block became his
    let mailing = a_workbench();
    bo_signed_up(&mailing.notifications).await;
    crate::notice_mailing::mail_blocked_by(&mailing, BlockedBy::Account(bo())).await;

    // when: bo is mentioned
    let notice = noted_for_bo(&mailing.notifications, mentioned()).await;
    mailed(&mailing.notifications, &notice).await;

    // then: no mail goes out, and the notice is recorded as not delivered by mail
    assert!(mailing.mailbox.sent_to(BO).is_empty());
    assert_eq!(
        delivered_by_mail(&mailing.notifications, &notice).await,
        Some(false)
    );
}
