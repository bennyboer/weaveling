use std::ops::Deref;

use std::slice;
use transacting::{Transaction, Transactions, Tried};

use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use notifications_core::{
    About, CatalogError, Channel, Channels, FeedbackLink, GuestInvitationLink, GuestLink,
    InvitationLink, InvitedInto, NoticeCatalog, NoticeId, NoticeSummary, Person, ProjectLink,
    ProjectName, ReadingCopyLink, Role, Sharable, Shared, SpokenLanguage, Subject, Undelivered,
};
use speech::Language;
use time::OffsetDateTime;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: NoticeCatalog;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Store> {
        Committing {
            catalog: self.store(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    transactions: &'a dyn Transactions,
}

impl<C: NoticeCatalog> Committing<'_, C> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub fn uncommitted(&self) -> &C {
        self.catalog
    }

    pub async fn notices_of(&self, account: &AccountId) -> Result<Vec<NoticeId>, CatalogError> {
        let mut transaction = self.begun().await;

        self.catalog.notices_of(&mut transaction, account).await
    }

    pub async fn notices_about(&self, subject: &Subject) -> Result<Vec<NoticeId>, CatalogError> {
        let mut transaction = self.begun().await;

        self.catalog.notices_about(&mut transaction, subject).await
    }

    pub async fn notices_of_guest(&self, guest: &GuestLink) -> Result<Vec<NoticeId>, CatalogError> {
        let mut transaction = self.begun().await;

        self.catalog.notices_of_guest(&mut transaction, guest).await
    }

    pub async fn account_at(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<AccountId>, CatalogError> {
        let mut transaction = self.begun().await;

        self.catalog.account_at(&mut transaction, email).await
    }

    pub async fn accounts_noticed_about(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<AccountId>, CatalogError> {
        let mut transaction = self.begun().await;

        self.catalog
            .accounts_noticed_about(&mut transaction, project)
            .await
    }

    pub async fn remember(&self, summary: &NoticeSummary) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn remember_person(&self, person: &Person) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_person(transaction, person)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_person(&self, account: &AccountId) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget_person(transaction, account)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn remember_language(&self, spoken: &SpokenLanguage) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_language(transaction, spoken)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn remember_project_name(&self, named: &ProjectName) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember_project_name(transaction, named)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn lay_project_tombstone(
        &self,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .lay_project_tombstone(transaction, project, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget(&self, notice: &NoticeId) -> Result<(), CatalogError> {
        self.forget_at(notice, OffsetDateTime::UNIX_EPOCH).await
    }

    pub async fn forget_at(
        &self,
        notice: &NoticeId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, notice, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_notice_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            let done = self
                .catalog
                .forget_notice_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget_project_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            let done = self
                .catalog
                .forget_project_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)?;

            Ok(done)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

impl<C> Deref for Committing<'_, C> {
    type Target = C;

    fn deref(&self) -> &C {
        self.catalog
    }
}

pub fn a_summary(account: &str, noted_at: i64, version: u64, dismissed: bool) -> NoticeSummary {
    NoticeSummary {
        id: NoticeId::generate(clock::at(noted_at)),
        version: Version::of(version),
        account: Some(AccountId::from(account)),
        about: About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
            by: Some(AccountId::from("account_ada")),
        },
        channels: Channels::from([Channel::Bell]),
        noted_at: clock::at(noted_at),
        dismissed_at: dismissed.then(|| clock::at(noted_at + 600)),
    }
}

async fn open_for(
    catalog: &Committing<'_, impl NoticeCatalog>,
    account: &str,
) -> Vec<NoticeSummary> {
    catalog
        .open_for(&AccountId::from(account), Channel::Bell, 100)
        .await
        .expect("listing should succeed")
}

async fn remembered(catalog: &Committing<'_, impl NoticeCatalog>, summary: &NoticeSummary) {
    catalog
        .remember(summary)
        .await
        .expect("remembering should succeed");
}

pub async fn the_open_notices_of_an_account_are_listed_for_it_alone(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: an open notice for bo and one for cy
    let bo_s = a_summary("account_bo", 1_000, 1, false);
    remembered(catalog, &bo_s).await;
    remembered(catalog, &a_summary("account_cy", 1_000, 1, false)).await;

    // then: bo's alone are listed for bo
    assert_eq!(open_for(catalog, "account_bo").await, vec![bo_s]);
    // and: none for an account without any
    assert!(open_for(catalog, "account_dee").await.is_empty());
}

pub async fn a_notice_by_mail_alone_is_not_open_in_the_bell_but_listed_to_be_forgotten(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice for bo in the bell, and one by mail alone
    let in_bell = NoticeSummary {
        channels: Channels::from([Channel::Bell, Channel::Mail]),
        ..a_summary("account_bo", 1_000, 1, false)
    };
    let by_mail = NoticeSummary {
        channels: Channels::from([Channel::Mail]),
        ..a_summary("account_bo", 2_000, 1, false)
    };
    for summary in [&in_bell, &by_mail] {
        remembered(catalog, summary).await;
    }

    // then: only the one in the bell is open in the bell
    assert_eq!(open_for(catalog, "account_bo").await, vec![in_bell.clone()]);
    // and: both are open by mail, the newest first
    assert_eq!(
        catalog
            .open_for(&AccountId::from("account_bo"), Channel::Mail, 100)
            .await
            .expect("listing should succeed"),
        vec![by_mail.clone(), in_bell.clone()]
    );
    // and: both are listed for bo, to be forgotten in time
    let mut listed = catalog
        .notices_of(&AccountId::from("account_bo"))
        .await
        .expect("asking should succeed");
    listed.sort();
    let mut expected = vec![in_bell.id, by_mail.id];
    expected.sort();
    assert_eq!(listed, expected);
}

pub async fn a_notice_for_a_bare_address_is_listed_for_no_account_and_forgotten_in_time(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice by mail for a bare address, noted long ago, and an open one for bo
    let for_an_address = NoticeSummary {
        account: None,
        channels: Channels::from([Channel::Mail]),
        ..a_summary("account_bo", 1_000, 1, false)
    };
    let for_bo = a_summary("account_bo", 9_000, 1, false);
    for summary in [&for_an_address, &for_bo] {
        remembered(catalog, summary).await;
    }

    // then: it is open for no account
    assert_eq!(open_for(catalog, "account_bo").await, vec![for_bo.clone()]);
    assert_eq!(
        catalog
            .notices_of(&AccountId::from("account_bo"))
            .await
            .expect("asking should succeed"),
        vec![for_bo.id]
    );
    // and: no account is named as noticed about its project but bo
    assert_eq!(
        catalog
            .accounts_noticed_about(&ProjectLink::from("project_1"))
            .await
            .expect("asking should succeed"),
        vec![AccountId::from("account_bo")]
    );
    // and: it is due to be forgotten in time, like any other
    assert_eq!(
        catalog
            .due_for_forgetting(clock::at(2_000), clock::at(2_000), 10)
            .await
            .expect("asking should succeed"),
        vec![for_an_address.id]
    );
}

pub async fn the_newest_notice_comes_first(catalog: &Committing<'_, impl NoticeCatalog>) {
    // given: an older and a newer notice for bo
    let older = a_summary("account_bo", 1_000, 1, false);
    let newer = a_summary("account_bo", 2_000, 1, false);
    remembered(catalog, &older).await;
    remembered(catalog, &newer).await;

    // then: the newer is listed first
    assert_eq!(open_for(catalog, "account_bo").await, vec![newer, older]);
}

pub async fn no_more_open_notices_are_listed_than_asked_the_newest_first_and_all_are_counted(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: three open notices for bo, a dismissed one, and one for cy
    let oldest = a_summary("account_bo", 1_000, 1, false);
    let older = a_summary("account_bo", 2_000, 1, false);
    let newest = a_summary("account_bo", 3_000, 1, false);
    for summary in [
        &oldest,
        &older,
        &newest,
        &a_summary("account_bo", 4_000, 2, true),
        &a_summary("account_cy", 5_000, 1, false),
    ] {
        remembered(catalog, summary).await;
    }

    // when: bo's open notices are listed, two at most
    let listed = catalog
        .open_for(&AccountId::from("account_bo"), Channel::Bell, 2)
        .await
        .expect("listing should succeed");

    // then: the newest two are listed, the newest first
    assert_eq!(listed, vec![newest, older]);
    // and: all three open ones are counted
    assert_eq!(
        catalog
            .count_open_for(&AccountId::from("account_bo"), Channel::Bell)
            .await
            .expect("counting should succeed"),
        3
    );
    // and: none are counted by a channel none of them comes by
    assert_eq!(
        catalog
            .count_open_for(&AccountId::from("account_bo"), Channel::Mail)
            .await
            .expect("counting should succeed"),
        0
    );
}

pub async fn a_dismissed_notice_is_listed_no_more(catalog: &Committing<'_, impl NoticeCatalog>) {
    // given: a listed notice
    let noted = a_summary("account_bo", 1_000, 1, false);
    remembered(catalog, &noted).await;

    // when: its dismissing is remembered
    remembered(
        catalog,
        &NoticeSummary {
            version: Version::of(2),
            dismissed_at: Some(clock::at(1_600)),
            ..noted
        },
    )
    .await;

    // then: it is listed no more
    assert!(open_for(catalog, "account_bo").await.is_empty());
}

pub async fn a_version_heard_late_changes_nothing(catalog: &Committing<'_, impl NoticeCatalog>) {
    // given: a dismissed notice
    let noted = a_summary("account_bo", 1_000, 1, false);
    let dismissed = NoticeSummary {
        version: Version::of(2),
        dismissed_at: Some(clock::at(1_600)),
        ..noted.clone()
    };
    remembered(catalog, &dismissed).await;

    // when: its noting is heard late
    remembered(catalog, &noted).await;

    // then: it stays dismissed
    assert!(
        open_for(catalog, "account_bo").await.is_empty(),
        "a notice dismissed stays dismissed, however late its noting is heard"
    );
}

pub async fn every_role_and_who_changed_it_read_back_as_they_were_kept(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: notices about each role, with and without who changed it
    let mut kept = Vec::new();
    for (at, role, by) in [
        (3_000, Role::Owner, Some("account_ada")),
        (2_000, Role::Author, None),
        (1_000, Role::Reader, Some("account_cy")),
    ] {
        let summary = NoticeSummary {
            about: About::RoleChanged {
                project: ProjectLink::from("project_1"),
                role,
                by: by.map(AccountId::from),
            },
            ..a_summary("account_bo", at, 1, false)
        };
        remembered(catalog, &summary).await;
        kept.push(summary);
    }

    // then: they read back as they were kept
    assert_eq!(open_for(catalog, "account_bo").await, kept);
}

pub async fn a_mention_reads_back_as_it_was_kept(catalog: &Committing<'_, impl NoticeCatalog>) {
    // given: a notice of bo mentioned by ada, which bo reads as a guest in a copy shared with it
    let summary = NoticeSummary {
        about: About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
            quote: None,
        },
        ..a_summary("account_bo", 1_000, 1, false)
    };
    remembered(catalog, &summary).await;

    // then: it reads back as it was kept
    assert_eq!(open_for(catalog, "account_bo").await, vec![summary]);
}

pub async fn a_mention_of_a_guest_is_kept_for_no_account_and_found_by_its_comment_and_its_guest(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice of ada mentioning lena, a guest, kept for her bare address
    let summary = NoticeSummary {
        account: None,
        about: About::GuestMentioned {
            guest: GuestLink::from("guest_lena"),
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            subject_name: "Chapters 1–3".to_owned(),
            token: "guest_lena.secret".to_owned(),
            by: Some(AccountId::from("account_ada")),
            quote: None,
        },
        channels: Channels::from([Channel::Mail]),
        ..a_summary("account_bo", 1_000, 1, false)
    };
    remembered(catalog, &summary).await;

    // then: it is found by the comment, so it goes with it
    assert_eq!(
        catalog
            .notices_about(&Subject::Feedback(FeedbackLink::from("feedback_1")))
            .await
            .expect("finding should succeed"),
        vec![summary.id]
    );
    // and: it is found by its guest, so it goes with them, and nobody else's is
    assert_eq!(
        catalog
            .notices_of_guest(&GuestLink::from("guest_lena"))
            .await
            .expect("finding should succeed"),
        vec![summary.id]
    );
    assert!(
        catalog
            .notices_of_guest(&GuestLink::from("guest_priya"))
            .await
            .expect("finding should succeed")
            .is_empty()
    );
}

pub async fn a_copy_shared_reads_back_as_it_was_kept_and_is_found_by_its_invitation(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice of a copy ada shared with bo, and one shared by someone unknown
    let shared = |invitation: &str, by: Option<&str>| About::SharedWithYou {
        project: ProjectLink::from("project_1"),
        shared: Shared {
            what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
            name: "Draft".to_owned(),
            open_until: None,
        },
        invitation: GuestInvitationLink::from(invitation),
        token: format!("token_of_{invitation}"),
        forget_token: Some("forget_token".to_owned()),
        asks_password: false,
        by: by.map(AccountId::from),
        for_account: false,
    };
    let by_ada = NoticeSummary {
        about: shared("guest_invitation_1", Some("account_ada")),
        ..a_summary("account_bo", 2_000, 1, false)
    };
    let by_someone = NoticeSummary {
        about: shared("guest_invitation_2", None),
        ..a_summary("account_bo", 1_000, 1, false)
    };
    for summary in [&by_ada, &by_someone] {
        remembered(catalog, summary).await;
    }

    // then: each reads back as it was kept
    assert_eq!(
        open_for(catalog, "account_bo").await,
        vec![by_ada.clone(), by_someone]
    );
    // and: the first is found by its invitation
    assert_eq!(
        catalog
            .notices_about(&Subject::GuestInvitation(GuestInvitationLink::from(
                "guest_invitation_1"
            )))
            .await
            .expect("finding should succeed"),
        vec![by_ada.id]
    );
}

pub async fn a_notice_that_could_not_be_delivered_reads_back_as_it_was_kept_with_its_subject(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice for ada that her link for tomas could not be delivered
    let not_delivered = NoticeSummary {
        about: About::NotDelivered {
            to: Undelivered::Address(
                EmailAddress::new("tomas@example.net").expect("an address is fine"),
            ),
            about: Box::new(About::SharedWithYou {
                project: ProjectLink::from("project_1"),
                shared: Shared {
                    what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                    name: "Draft".to_owned(),
                    open_until: Some(clock::at(9_000)),
                },
                invitation: GuestInvitationLink::from("guest_invitation_1"),
                token: "token_for_tomas".to_owned(),
                forget_token: Some("forget_token".to_owned()),
                asks_password: true,
                by: Some(AccountId::from("account_ada")),
                for_account: false,
            }),
        },
        ..a_summary("account_ada", 1_000, 1, false)
    };
    remembered(catalog, &not_delivered).await;

    // then: it reads back as it was kept
    assert_eq!(
        open_for(catalog, "account_ada").await,
        vec![not_delivered.clone()]
    );
    // and: it is found by the invitation it is about
    assert_eq!(
        catalog
            .notices_about(&Subject::GuestInvitation(GuestInvitationLink::from(
                "guest_invitation_1"
            )))
            .await
            .expect("finding should succeed"),
        vec![not_delivered.id]
    );
}

pub async fn an_invitation_into_the_instance_names_no_project_and_reads_back_with_its_invitation(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a notice that ada could not be told of an invitation into the instance, and one into a project
    let into_the_instance = NoticeSummary {
        about: About::NotDelivered {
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
        ..a_summary("account_ada", 2_000, 1, false)
    };
    let into_a_project = NoticeSummary {
        about: About::Invited {
            into: InvitedInto::Project {
                project: ProjectLink::from("project_1"),
                role: Role::Reader,
            },
            invitation: InvitationLink::from("invitation_2"),
            token: "token_for_ada".to_owned(),
            by: None,
            for_account: false,
        },
        ..a_summary("account_ada", 1_000, 1, false)
    };
    remembered(catalog, &into_the_instance).await;
    remembered(catalog, &into_a_project).await;

    // then: both read back as they were kept, the first in no project
    assert_eq!(
        open_for(catalog, "account_ada").await,
        vec![into_the_instance.clone(), into_a_project.clone()]
    );
    // and: each is found by the invitation it is about
    for (invitation, notice) in [
        ("invitation_1", into_the_instance.id),
        ("invitation_2", into_a_project.id),
    ] {
        assert_eq!(
            catalog
                .notices_about(&Subject::Invitation(InvitationLink::from(invitation)))
                .await
                .expect("finding should succeed"),
            vec![notice]
        );
    }
}

pub async fn the_notices_about_a_subject_are_found_for_whomever_dismissed_or_not(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: bo and cy mentioned in feedback 1, bo's notice dismissed
    let mention = |feedback: &str| About::Mentioned {
        project: ProjectLink::from("project_1"),
        feedback: FeedbackLink::from(feedback),
        by: AccountId::from("account_ada"),
        as_guest_in: None,
        quote: None,
    };
    let for_bo = NoticeSummary {
        about: mention("feedback_1"),
        ..a_summary("account_bo", 1_000, 2, true)
    };
    let for_cy = NoticeSummary {
        about: mention("feedback_1"),
        ..a_summary("account_cy", 2_000, 1, false)
    };
    // and: cy mentioned in feedback 2, and a role changed
    let elsewhere = NoticeSummary {
        about: mention("feedback_2"),
        ..a_summary("account_cy", 3_000, 1, false)
    };
    let a_role = a_summary("account_bo", 4_000, 1, false);
    for summary in [&for_bo, &for_cy, &elsewhere, &a_role] {
        remembered(catalog, summary).await;
    }

    // when: the notices about feedback 1 are asked for
    let found = catalog
        .notices_about(&Subject::Feedback(FeedbackLink::from("feedback_1")))
        .await
        .expect("finding should succeed");

    // then: bo's and cy's are found, and nothing else
    let mut expected = vec![for_bo.id, for_cy.id];
    expected.sort();
    assert_eq!(found, expected);
}

fn a_person(account: &str, name: &str) -> Person {
    Person {
        account: AccountId::from(account),
        name: name.to_owned(),
        email: an_address(account),
    }
}

fn an_address(account: &str) -> EmailAddress {
    EmailAddress::new(&format!("{account}@example.org")).expect("an address is fine")
}

pub async fn a_person_is_named_as_last_told_and_nobody_unknown_is_named(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a person told twice
    for name in ["Ada", "Ada Lovelace"] {
        catalog
            .remember_person(&a_person("account_ada", name))
            .await
            .expect("remembering should succeed");
    }

    // when: they and someone unknown are asked for
    let named = catalog
        .people(
            None,
            &[
                AccountId::from("account_ada"),
                AccountId::from("account_nobody"),
            ],
        )
        .await
        .expect("asking should succeed");

    // then: the person alone is named, as last told
    assert_eq!(named, vec![a_person("account_ada", "Ada Lovelace")]);
}

pub async fn a_person_forgotten_is_named_no_more_and_nobody_else_with_them(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: two people named
    for (account, name) in [("account_ada", "Ada"), ("account_bo", "Bo")] {
        catalog
            .remember_person(&a_person(account, name))
            .await
            .expect("remembering should succeed");
    }

    // when: one is forgotten, twice
    for _ in 0..2 {
        catalog
            .forget_person(&AccountId::from("account_ada"))
            .await
            .expect("forgetting should succeed");
    }

    // then: the other alone is named
    assert_eq!(
        catalog
            .people(
                None,
                &[
                    AccountId::from("account_ada"),
                    AccountId::from("account_bo")
                ]
            )
            .await
            .expect("asking should succeed"),
        vec![a_person("account_bo", "Bo")]
    );
}

pub async fn an_account_is_found_by_its_address_until_it_is_forgotten(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: two people remembered
    for (account, name) in [("account_ada", "Ada"), ("account_bo", "Bo")] {
        catalog
            .remember_person(&a_person(account, name))
            .await
            .expect("remembering should succeed");
    }

    // when: ada's address and one nobody has are looked up
    let found = catalog
        .account_at(&an_address("account_ada"))
        .await
        .expect("looking up should succeed");
    let nobody = catalog
        .account_at(&an_address("account_nobody"))
        .await
        .expect("looking up should succeed");

    // then: ada's address leads to her account, the other to none
    assert_eq!(found, Some(AccountId::from("account_ada")));
    assert_eq!(nobody, None);

    // when: ada is forgotten
    catalog
        .forget_person(&AccountId::from("account_ada"))
        .await
        .expect("forgetting should succeed");

    // then: her address leads to no account anymore
    assert_eq!(
        catalog
            .account_at(&an_address("account_ada"))
            .await
            .expect("looking up should succeed"),
        None
    );
}

pub async fn an_address_remembered_again_belongs_to_the_newer_account_alone(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: ada remembered with her address
    catalog
        .remember_person(&a_person("account_ada", "Ada"))
        .await
        .expect("remembering should succeed");

    // when: another account is remembered with the same address
    catalog
        .remember_person(&Person {
            email: an_address("account_ada"),
            ..a_person("account_ada_again", "Ada")
        })
        .await
        .expect("remembering should succeed");

    // then: the address leads to the newer account
    assert_eq!(
        catalog
            .account_at(&an_address("account_ada"))
            .await
            .expect("looking up should succeed"),
        Some(AccountId::from("account_ada_again"))
    );
    // and: the older account is forgotten
    assert!(
        catalog
            .people(None, &[AccountId::from("account_ada")])
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

pub async fn every_notice_of_an_account_is_named_dismissed_or_not_and_no_other_s(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: an open and a dismissed notice for bo, and one for cy
    let open = a_summary("account_bo", 1_000, 1, false);
    let dismissed = a_summary("account_bo", 2_000, 2, true);
    remembered(catalog, &open).await;
    remembered(catalog, &dismissed).await;
    remembered(catalog, &a_summary("account_cy", 1_000, 1, false)).await;

    // when: bo's notices are asked for
    let mut theirs = vec![open.id, dismissed.id];
    theirs.sort();

    // then: both are named, and cy's is not
    assert_eq!(
        catalog
            .notices_of(&AccountId::from("account_bo"))
            .await
            .expect("asking should succeed"),
        theirs
    );
    // and: none for an account without any
    assert!(
        catalog
            .notices_of(&AccountId::from("account_dee"))
            .await
            .expect("asking should succeed")
            .is_empty()
    );
}

fn spoken(account: &str, version: u64, language: Language) -> SpokenLanguage {
    SpokenLanguage {
        account: AccountId::from(account),
        version: Version::of(version),
        language,
    }
}

async fn language_of(
    catalog: &Committing<'_, impl NoticeCatalog>,
    account: &str,
) -> Option<Language> {
    catalog
        .language_of(None, &AccountId::from(account))
        .await
        .expect("asking should succeed")
}

pub async fn an_account_keeps_its_newest_language_however_late_an_older_one_is_heard(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: an account's languages told out of order
    for told in [
        spoken("account_ada", 2, Language::French),
        spoken("account_ada", 4, Language::Portuguese),
        spoken("account_ada", 3, Language::German),
    ] {
        catalog
            .remember_language(&told)
            .await
            .expect("remembering should succeed");
    }

    // then: it speaks its newest
    assert_eq!(
        language_of(catalog, "account_ada").await,
        Some(Language::Portuguese)
    );
    // and: an account never heard of speaks none
    assert_eq!(language_of(catalog, "account_nobody").await, None);
}

pub async fn a_person_forgotten_speaks_no_language_and_nobody_else_loses_theirs(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: two people speaking a language each
    for (account, language) in [
        ("account_ada", Language::German),
        ("account_bo", Language::Spanish),
    ] {
        catalog
            .remember_person(&a_person(account, account))
            .await
            .expect("remembering should succeed");
        catalog
            .remember_language(&spoken(account, 2, language))
            .await
            .expect("remembering should succeed");
    }

    // when: one is forgotten
    catalog
        .forget_person(&AccountId::from("account_ada"))
        .await
        .expect("forgetting should succeed");

    // then: they speak no language any more
    assert_eq!(language_of(catalog, "account_ada").await, None);
    // and: the other still speaks theirs
    assert_eq!(
        language_of(catalog, "account_bo").await,
        Some(Language::Spanish)
    );
}

fn a_name(version: u64, name: &str) -> ProjectName {
    ProjectName {
        project: ProjectLink::from("project_1"),
        version: Version::of(version),
        name: name.to_owned(),
    }
}

pub async fn a_project_keeps_its_newest_name_however_late_an_older_one_is_heard(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a project's names told out of order
    for told in [
        a_name(1, "Shared"),
        a_name(3, "Shared Again"),
        a_name(2, "Between"),
    ] {
        catalog
            .remember_project_name(&told)
            .await
            .expect("remembering should succeed");
    }

    // when: its and an unknown project's names are asked for
    let names = catalog
        .project_names(&[
            ProjectLink::from("project_1"),
            ProjectLink::from("project_unknown"),
        ])
        .await
        .expect("asking should succeed");

    // then: it alone is named, by its newest
    assert_eq!(names, vec![a_name(3, "Shared Again")]);
}

fn in_project(summary: NoticeSummary, project: &str) -> NoticeSummary {
    NoticeSummary {
        about: About::RoleChanged {
            project: ProjectLink::from(project),
            role: Role::Author,
            by: None,
        },
        ..summary
    }
}

pub async fn the_notices_of_a_deleted_project_are_listed_no_more(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: notices for bo about two projects
    let kept = in_project(a_summary("account_bo", 2_000, 1, false), "project_2");
    remembered(
        catalog,
        &in_project(a_summary("account_bo", 1_000, 1, false), "project_1"),
    )
    .await;
    remembered(catalog, &kept).await;

    // when: one project's tombstone is laid twice
    for _ in 0..2 {
        catalog
            .lay_project_tombstone(&ProjectLink::from("project_1"), clock::at(3_000))
            .await
            .expect("laying a tombstone should succeed however often");
    }

    // then: only the other's notice is listed
    assert_eq!(open_for(catalog, "account_bo").await, vec![kept]);
}

pub async fn the_name_of_a_deleted_project_is_forgotten_and_one_heard_late_is_not_kept(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a project's name known
    let project = ProjectLink::from("project_1");
    catalog
        .remember_project_name(&a_name(1, "Shared"))
        .await
        .expect("remembering should succeed");

    // when: the project is deleted
    catalog
        .lay_project_tombstone(&project, clock::at(3_000))
        .await
        .expect("laying a tombstone should succeed");
    // and: a name of it is heard late
    catalog
        .remember_project_name(&a_name(2, "Renamed meanwhile"))
        .await
        .expect("a name heard late is no failure");

    // then: it is named no more
    assert!(
        catalog
            .project_names(slice::from_ref(&project))
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: it has a tombstone
    assert!(
        catalog
            .has_project_tombstone(None, &project)
            .await
            .expect("asking should succeed")
    );
    // and: another project has none
    assert!(
        !catalog
            .has_project_tombstone(None, &ProjectLink::from("project_2"))
            .await
            .expect("asking should succeed")
    );
}

pub async fn the_accounts_with_open_notices_about_a_project_are_named_once_each(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: open notices about a project for two accounts, one of them twice
    remembered(
        catalog,
        &in_project(a_summary("account_bo", 1_000, 1, false), "project_1"),
    )
    .await;
    remembered(
        catalog,
        &in_project(a_summary("account_bo", 2_000, 1, false), "project_1"),
    )
    .await;
    remembered(
        catalog,
        &in_project(a_summary("account_cy", 1_000, 1, false), "project_1"),
    )
    .await;
    // and: one dismissed
    remembered(
        catalog,
        &in_project(a_summary("account_dee", 1_000, 2, true), "project_1"),
    )
    .await;
    // and: one about another project
    remembered(
        catalog,
        &in_project(a_summary("account_eve", 1_000, 1, false), "project_2"),
    )
    .await;

    // when: the accounts noticed about the project are asked for
    let noticed = catalog
        .accounts_noticed_about(&ProjectLink::from("project_1"))
        .await
        .expect("asking should succeed");

    // then: those with open notices are named once each
    assert_eq!(
        noticed,
        vec![AccountId::from("account_bo"), AccountId::from("account_cy")],
        "whoever has dismissed theirs has nothing to be told"
    );
}

pub async fn notices_long_dismissed_long_noted_or_of_a_deleted_project_are_due_and_forgotten(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: notices long and lately dismissed, long and lately noted, and one of a deleted project
    let long_dismissed = NoticeSummary {
        version: Version::of(2),
        dismissed_at: Some(clock::at(1_000)),
        ..a_summary("account_bo", 900, 1, false)
    };
    let lately_dismissed = NoticeSummary {
        version: Version::of(2),
        dismissed_at: Some(clock::at(5_000)),
        ..a_summary("account_bo", 900, 1, false)
    };
    let long_noted = a_summary("account_bo", 1_000, 1, false);
    let lately_noted = a_summary("account_bo", 5_000, 1, false);
    let of_a_deleted_project = in_project(a_summary("account_bo", 5_000, 1, false), "project_gone");
    for summary in [
        &long_dismissed,
        &lately_dismissed,
        &long_noted,
        &lately_noted,
        &of_a_deleted_project,
    ] {
        remembered(catalog, summary).await;
    }
    catalog
        .lay_project_tombstone(&ProjectLink::from("project_gone"), clock::at(5_000))
        .await
        .expect("laying a tombstone should succeed");

    // when: what is due is asked for
    let mut due = catalog
        .due_for_forgetting(clock::at(2_000), clock::at(2_000), 10)
        .await
        .expect("asking should succeed");
    // then: the long dismissed, the long noted and the deleted project's are due
    due.sort();
    let mut expected = vec![long_dismissed.id, long_noted.id, of_a_deleted_project.id];
    expected.sort();
    assert_eq!(due, expected);
    // and: no more at once than asked
    assert_eq!(
        catalog
            .due_for_forgetting(clock::at(2_000), clock::at(2_000), 2)
            .await
            .expect("asking should succeed")
            .len(),
        2,
        "no more at once than asked for"
    );

    // when: they are forgotten
    for notice in &due {
        catalog
            .forget(notice)
            .await
            .expect("forgetting should succeed");
    }
    // then: nothing is due
    assert!(
        catalog
            .due_for_forgetting(clock::at(2_000), clock::at(2_000), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: the lately noted alone is listed
    assert_eq!(open_for(catalog, "account_bo").await, vec![lately_noted]);
}

pub async fn old_project_tombstones_are_forgotten_oldest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: project tombstones laid at different moments
    for (project, laid) in [
        ("project_a", 1_000),
        ("project_b", 2_000),
        ("project_c", 9_000),
    ] {
        catalog
            .lay_project_tombstone(&ProjectLink::from(project), clock::at(laid))
            .await
            .expect("laying a tombstone should succeed");
    }

    // when: at most one laid before a moment is forgotten, and then the rest
    let first = catalog
        .forget_project_tombstones_laid_before(clock::at(5_000), 1)
        .await
        .expect("forgetting should succeed");
    let oldest_gone_first = !catalog
        .has_project_tombstone(None, &ProjectLink::from("project_a"))
        .await
        .expect("asking should succeed")
        && catalog
            .has_project_tombstone(None, &ProjectLink::from("project_b"))
            .await
            .expect("asking should succeed");
    let rest = catalog
        .forget_project_tombstones_laid_before(clock::at(5_000), 10)
        .await
        .expect("forgetting should succeed");

    // then: one is forgotten each time
    assert_eq!((first, rest), (1, 1));
    // and: the oldest first
    assert!(oldest_gone_first, "the oldest goes first");
    // and: the one laid after the moment stands
    for (project, kept) in [
        ("project_a", false),
        ("project_b", false),
        ("project_c", true),
    ] {
        assert_eq!(
            catalog
                .has_project_tombstone(None, &ProjectLink::from(project))
                .await
                .expect("asking should succeed"),
            kept,
            "{project}"
        );
    }
}

pub async fn a_forgotten_notice_heard_of_late_is_not_remembered_again(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a forgotten notice
    let notice = a_summary("account_bo", 1_000, 1, false);
    remembered(catalog, &notice).await;
    catalog
        .forget_at(&notice.id, clock::at(2_000))
        .await
        .expect("forgetting should succeed");

    // when: a newer version of it is heard late
    remembered(
        catalog,
        &NoticeSummary {
            version: Version::of(2),
            ..notice.clone()
        },
    )
    .await;

    // then: it is not listed
    assert!(
        open_for(catalog, "account_bo").await.is_empty(),
        "a cataloguing that read the notice before it was forgotten must not bring it back"
    );
}

pub async fn notice_tombstones_are_forgotten_oldest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: notices forgotten at different moments
    let notices: Vec<NoticeSummary> = (1..=3)
        .map(|nth| a_summary("account_bo", nth * 1_000, 1, false))
        .collect();
    for (notice, seconds) in notices.iter().zip([3_000, 1_000, 2_000]) {
        catalog
            .forget_at(&notice.id, clock::at(seconds))
            .await
            .expect("forgetting should succeed");
    }

    // then: forgetting at most two of their tombstones forgets two
    assert_eq!(
        catalog
            .forget_notice_tombstones_laid_before(clock::at(9_000), 2)
            .await
            .expect("forgetting tombstones should succeed"),
        2
    );
    // when: each notice is heard of late
    for notice in &notices {
        remembered(catalog, notice).await;
    }
    // then: only those whose tombstones are gone are listed again, the oldest
    let mut open: Vec<NoticeId> = open_for(catalog, "account_bo")
        .await
        .iter()
        .map(|summary| summary.id)
        .collect();
    open.sort();
    let mut forgotten_first = vec![notices[1].id, notices[2].id];
    forgotten_first.sort();
    assert_eq!(open, forgotten_first, "the oldest tombstones went first");
}

pub async fn what_a_transaction_wrote_is_read_there_before_it_commits(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a transaction not finished yet that lists a mention of lena and a notice for bo
    let mention = NoticeSummary {
        account: None,
        about: About::GuestMentioned {
            guest: GuestLink::from("guest_lena"),
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            subject_name: "Chapters 1–3".to_owned(),
            token: "guest_lena.secret".to_owned(),
            by: Some(AccountId::from("account_ada")),
            quote: None,
        },
        channels: Channels::from([Channel::Mail]),
        ..a_summary("account_bo", 1_000, 1, false)
    };
    let for_bo = a_summary("account_bo", 2_000, 1, false);
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    for summary in [&mention, &for_bo] {
        uncommitted
            .remember(&mut transaction, summary)
            .await
            .expect("remembering should succeed");
    }
    // and: names ada, tells her language, and lays a tombstone for another project
    uncommitted
        .remember_person(&mut transaction, &a_person("account_ada", "Ada"))
        .await
        .expect("remembering should succeed");
    uncommitted
        .remember_language(
            &mut transaction,
            &spoken("account_ada", 1, Language::German),
        )
        .await
        .expect("remembering should succeed");
    uncommitted
        .lay_project_tombstone(
            &mut transaction,
            &ProjectLink::from("project_2"),
            clock::at(3_000),
        )
        .await
        .expect("laying a tombstone should succeed");

    // expect: the same transaction names ada, finds her by her address and knows her language
    let ada = AccountId::from("account_ada");
    assert_eq!(
        uncommitted
            .people(Some(&mut transaction), slice::from_ref(&ada))
            .await
            .expect("naming should succeed"),
        vec![a_person("account_ada", "Ada")]
    );
    assert_eq!(
        uncommitted
            .account_at(&mut transaction, &an_address("account_ada"))
            .await
            .expect("looking up should succeed"),
        Some(ada.clone())
    );
    assert_eq!(
        uncommitted
            .language_of(Some(&mut transaction), &ada)
            .await
            .expect("asking should succeed"),
        Some(Language::German)
    );
    // and: finds the notices it listed by account, subject and guest
    assert_eq!(
        uncommitted
            .notices_of(&mut transaction, &AccountId::from("account_bo"))
            .await
            .expect("asking should succeed"),
        vec![for_bo.id]
    );
    assert_eq!(
        uncommitted
            .notices_about(
                &mut transaction,
                &Subject::Feedback(FeedbackLink::from("feedback_1"))
            )
            .await
            .expect("finding should succeed"),
        vec![mention.id]
    );
    assert_eq!(
        uncommitted
            .notices_of_guest(&mut transaction, &GuestLink::from("guest_lena"))
            .await
            .expect("finding should succeed"),
        vec![mention.id]
    );
    // and: names bo as noticed about the project
    assert_eq!(
        uncommitted
            .accounts_noticed_about(&mut transaction, &ProjectLink::from("project_1"))
            .await
            .expect("asking should succeed"),
        vec![AccountId::from("account_bo")]
    );
    // and: sees the tombstone it laid, and none for a project it did not bury
    assert!(
        uncommitted
            .has_project_tombstone(Some(&mut transaction), &ProjectLink::from("project_2"))
            .await
            .expect("asking should succeed")
    );
    assert!(
        !uncommitted
            .has_project_tombstone(Some(&mut transaction), &ProjectLink::from("project_3"))
            .await
            .expect("asking should succeed")
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a listed notice and a project's name
    let kept = a_summary("account_bo", 1_000, 1, false);
    remembered(catalog, &kept).await;
    let named = ProjectName {
        project: ProjectLink::from("project_1"),
        version: Version::of(1),
        name: "Shared".to_owned(),
    };
    catalog
        .remember_project_name(&named)
        .await
        .expect("remembering should succeed");
    // when: a transaction remembers, names a person, forgets and lays a tombstone
    let mut transaction = catalog.begun().await;
    let uncommitted = catalog.uncommitted();
    uncommitted
        .remember(&mut transaction, &a_summary("account_bo", 2_000, 1, false))
        .await
        .expect("remembering should succeed");
    uncommitted
        .remember_person(&mut transaction, &a_person("account_ada", "Ada"))
        .await
        .expect("remembering should succeed");
    uncommitted
        .forget(&mut transaction, &kept.id, clock::at(3_000))
        .await
        .expect("forgetting should succeed");
    uncommitted
        .lay_project_tombstone(
            &mut transaction,
            &ProjectLink::from("project_1"),
            clock::at(3_000),
        )
        .await
        .expect("laying a tombstone should succeed");

    // and: it is dropped
    drop(transaction);

    // then: the list is as it was
    assert_eq!(open_for(catalog, "account_bo").await, vec![kept]);
    // and: nobody is named
    assert!(
        catalog
            .people(None, &[AccountId::from("account_ada")])
            .await
            .expect("naming should succeed")
            .is_empty()
    );
    // and: the name stands
    assert_eq!(
        catalog
            .project_names(&[ProjectLink::from("project_1")])
            .await
            .expect("naming should succeed"),
        vec![named]
    );
}

pub async fn project_tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand(
    catalog: &Committing<'_, impl NoticeCatalog>,
) {
    // given: a project's tombstone
    catalog
        .lay_project_tombstone(&ProjectLink::from("project_1"), clock::at(3_000))
        .await
        .expect("laying a tombstone should succeed");
    // when: a transaction forgets it
    let mut transaction = catalog.begun().await;
    catalog
        .uncommitted()
        .forget_project_tombstones_laid_before(&mut transaction, clock::at(5_000), 10)
        .await
        .expect("forgetting tombstones should succeed");

    // and: it is dropped
    drop(transaction);

    // then: it still stands to be forgotten
    assert_eq!(
        catalog
            .forget_project_tombstones_laid_before(clock::at(5_000), 10)
            .await
            .expect("forgetting tombstones should succeed"),
        1
    );
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            what_a_transaction_wrote_is_read_there_before_it_commits
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_forgotten_notice_heard_of_late_is_not_remembered_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            notice_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            project_tombstones_forgotten_in_a_transaction_that_is_dropped_still_stand
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_open_notices_of_an_account_are_listed_for_it_alone
        );
        $crate::catalog_conformance_case!($workbench, the_newest_notice_comes_first);
        $crate::catalog_conformance_case!(
            $workbench,
            no_more_open_notices_are_listed_than_asked_the_newest_first_and_all_are_counted
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_notice_that_could_not_be_delivered_reads_back_as_it_was_kept_with_its_subject
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_invitation_into_the_instance_names_no_project_and_reads_back_with_its_invitation
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_notice_for_a_bare_address_is_listed_for_no_account_and_forgotten_in_time
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_notice_by_mail_alone_is_not_open_in_the_bell_but_listed_to_be_forgotten
        );
        $crate::catalog_conformance_case!($workbench, a_dismissed_notice_is_listed_no_more);
        $crate::catalog_conformance_case!($workbench, a_version_heard_late_changes_nothing);
        $crate::catalog_conformance_case!(
            $workbench,
            every_role_and_who_changed_it_read_back_as_they_were_kept
        );
        $crate::catalog_conformance_case!($workbench, a_mention_reads_back_as_it_was_kept);
        $crate::catalog_conformance_case!(
            $workbench,
            a_mention_of_a_guest_is_kept_for_no_account_and_found_by_its_comment_and_its_guest
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_copy_shared_reads_back_as_it_was_kept_and_is_found_by_its_invitation
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_notices_about_a_subject_are_found_for_whomever_dismissed_or_not
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_person_is_named_as_last_told_and_nobody_unknown_is_named
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_project_keeps_its_newest_name_however_late_an_older_one_is_heard
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_account_keeps_its_newest_language_however_late_an_older_one_is_heard
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_person_forgotten_speaks_no_language_and_nobody_else_loses_theirs
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_notices_of_a_deleted_project_are_listed_no_more
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_name_of_a_deleted_project_is_forgotten_and_one_heard_late_is_not_kept
        );
        $crate::catalog_conformance_case!(
            $workbench,
            the_accounts_with_open_notices_about_a_project_are_named_once_each
        );
        $crate::catalog_conformance_case!(
            $workbench,
            notices_long_dismissed_long_noted_or_of_a_deleted_project_are_due_and_forgotten
        );
        $crate::catalog_conformance_case!(
            $workbench,
            old_project_tombstones_are_forgotten_oldest_first_and_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            a_person_forgotten_is_named_no_more_and_nobody_else_with_them
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_account_is_found_by_its_address_until_it_is_forgotten
        );
        $crate::catalog_conformance_case!(
            $workbench,
            an_address_remembered_again_belongs_to_the_newer_account_alone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            every_notice_of_an_account_is_named_dismissed_or_not_and_no_other_s
        );
    };
}
