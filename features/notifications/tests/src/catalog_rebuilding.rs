use clock::Clock;
use eventsourcing::{AccountId, Version};
use inbox::KeptHandler;
use notifications_core::{
    About, Channel, Channels, NoticeCatalog, NoticeId, NoticeSummary, ProjectLink, Recipient, Role,
};
use notifications_messaging::{CatalogueNoticeListener, NOTICE_CATALOG, NOTICE_CATALOG_SHAPE};
use rebuilds_support::{RebuildRequestDTO, RebuildRuns, Run, Standing, StartedBy};
use transactions::{InMemoryTransactions, Transactions};

use crate::wiring;
use crate::wiring::Wired;

fn made_an_author() -> About {
    About::RoleChanged {
        project: ProjectLink::from("project_1"),
        role: Role::Author,
        by: Some(AccountId::from("account_ada")),
    }
}

impl Wired {
    async fn rebuild_started(&self) {
        let mut run = Run::never(
            NOTICE_CATALOG,
            &[CatalogueNoticeListener::NAME],
            "notifications",
            NOTICE_CATALOG_SHAPE,
        );
        run.start(
            StartedBy::Operator {
                account: "account_1".to_owned(),
            },
            0,
            self.clock.now(),
        );
        let transactions = InMemoryTransactions::new();
        let mut transaction = transactions.begin().await.expect("beginning");
        assert!(
            self.rebuilds
                .keep(&mut transaction, &run, None)
                .await
                .expect("keeping")
        );
        transaction.finish().await.expect("finishing");
    }

    async fn open_for_bo(&self) -> Vec<NoticeId> {
        self.catalog
            .open_for(&AccountId::from("account_bo"), Channel::Bell, 100)
            .await
            .expect("listing should succeed")
            .into_iter()
            .map(|summary| summary.id)
            .collect()
    }
}

#[tokio::test]
async fn a_rebuild_lists_every_notice_and_forgets_what_has_no_stream() {
    // given: a notice noted for bo, whose entry in the list was never written
    let wired = wiring::a_workbench().await;
    let noted = wired
        .notifications
        .note(
            None,
            Recipient::Account(AccountId::from("account_bo")),
            made_an_author(),
        )
        .await
        .expect("noting should succeed")
        .expect("its project is not deleted");
    // and: an entry kept for a notice nobody ever noted
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning");
    wired
        .catalog
        .remember(
            &mut transaction,
            &NoticeSummary {
                id: NoticeId::generate(clock::at(500)),
                version: Version::of(1),
                account: Some(AccountId::from("account_bo")),
                about: made_an_author(),
                channels: Channels::from([Channel::Bell]),
                noted_at: clock::at(500),
                dismissed_at: None,
            },
        )
        .await
        .expect("remembering should succeed");
    transaction.finish().await.expect("finishing");
    // and: an operator asked for the notice catalog to be rebuilt
    wired.rebuild_started().await;

    // when: the chore comes round
    wired.rebuilding.carry_out().await.expect("a round");

    // then: only the notice noted is listed
    assert_eq!(wired.open_for_bo().await, vec![noted]);
    // and: the rebuild is up to date
    let run = wired
        .rebuilds
        .run_of(NOTICE_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::UpToDate);
    assert_eq!(run.rebuild.done, 2);
}

#[tokio::test]
async fn a_rebuild_of_the_notice_catalog_asked_for_starts_through_the_one_start_listener() {
    // given: the feature as wired, its project names copied besides its own list
    let wired = wiring::a_workbench().await;
    let operator = StartedBy::Operator {
        account: "account_1".to_owned(),
    };

    // when: an operator asks for the notice catalog to be rebuilt
    wired
        .hearing_by(
            "start-notification-rebuilds",
            &RebuildRequestDTO {
                list: NOTICE_CATALOG.to_owned(),
                by: operator.clone(),
                requested_at: wired.clock.now(),
            }
            .message(),
        )
        .await;

    // then: the rebuild of the notice catalog runs, started by the operator
    let run = wired
        .rebuilds
        .run_of(NOTICE_CATALOG)
        .await
        .expect("reading")
        .expect("a run");
    assert_eq!(run.rebuild.standing, Standing::Running);
    assert_eq!(run.rebuild.started_by, operator);
}
