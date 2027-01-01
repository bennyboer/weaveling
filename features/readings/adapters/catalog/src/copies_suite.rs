use eventsourcing::{AccountId, Agent};
use readings_core::{
    CatalogError, Extent, ProjectLink, ReadingCopyCatalog, ReadingCopyId, ReadingCopyName,
    ReadingCopySummary, Times,
};
use time::{Duration, OffsetDateTime};
use transactions::Tried;

use crate::suite::Committing;

impl<C: ReadingCopyCatalog> Committing<'_, C> {
    pub async fn remember(&self, summary: &ReadingCopySummary) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub async fn forget(&self, copy: &ReadingCopyId) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .forget(transaction, copy)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

fn a_copy(project: &str, named: &str, made_at: OffsetDateTime) -> ReadingCopySummary {
    ReadingCopySummary {
        copy: ReadingCopyId::generate(made_at),
        project: ProjectLink::from(project),
        name: ReadingCopyName::new(named).expect("a plain name is fine"),
        made_by: Agent::Account(AccountId::from("account_hedy")),
        made_at,
        extent: Extent::Work,
        times: Times {
            open_until: Some(made_at + Duration::days(30)),
            deleted_on: Some(made_at + Duration::days(90)),
        },
    }
}

async fn remembered(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
    summary: &ReadingCopySummary,
) {
    catalog
        .remember(summary)
        .await
        .expect("remembering should succeed");
}

async fn copies_of(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
    project: &str,
) -> Vec<ReadingCopySummary> {
    catalog
        .copies_of(&ProjectLink::from(project))
        .await
        .expect("asking should succeed")
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: a copy kept
    let kept = a_copy("project_loom", "For Lena", at(10));
    remembered(catalog, &kept).await;

    // when: in a transaction that is dropped, another copy is kept and the first forgotten
    {
        let mut transaction = catalog.begun().await;
        catalog
            .uncommitted()
            .remember(&mut transaction, &a_copy("project_loom", "Gone", at(20)))
            .await
            .expect("remembering should succeed");
        catalog
            .uncommitted()
            .forget(&mut transaction, &kept.copy)
            .await
            .expect("forgetting should succeed");
    }

    // then: only what was there before stands
    assert_eq!(copies_of(catalog, "project_loom").await, vec![kept]);
}

pub async fn a_project_with_no_copies_lists_none(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: a copy of another project
    remembered(catalog, &a_copy("project_other", "For Lena", at(10))).await;

    // expect: none for a project nobody made a copy of
    assert_eq!(copies_of(catalog, "project_loom").await, vec![]);
}

pub async fn the_copies_of_a_project_are_listed_newest_first(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: three copies of a project, two made at the same moment, and one of another project
    let oldest = a_copy("project_loom", "First draft", at(10));
    let newest = a_copy("project_loom", "Second draft", at(30));
    let beside_newest = a_copy("project_loom", "Second draft, again", at(30));
    for summary in [&newest, &oldest, &beside_newest] {
        remembered(catalog, summary).await;
    }
    remembered(catalog, &a_copy("project_other", "Elsewhere", at(20))).await;

    // when: the project's copies are asked for
    let listed = copies_of(catalog, "project_loom").await;

    // then: they are its own, the newest first, those made together by their ids, the later first
    let (earlier, later) = if newest.copy < beside_newest.copy {
        (newest, beside_newest)
    } else {
        (beside_newest, newest)
    };
    assert_eq!(listed, vec![later, earlier, oldest]);
}

pub async fn a_copy_reads_back_as_it_was_kept_whoever_made_it_and_whatever_it_holds(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: copies made by every kind of agent, holding every extent, with and without ends
    let kept = [
        ReadingCopySummary {
            made_by: Agent::Local,
            extent: Extent::Sections(3),
            times: Times {
                open_until: None,
                deleted_on: None,
            },
            ..a_copy("project_loom", "Local", at(10))
        },
        ReadingCopySummary {
            made_by: Agent::System,
            extent: Extent::Scenes(2),
            times: Times {
                open_until: Some(at(10) + Duration::milliseconds(1_500)),
                deleted_on: None,
            },
            ..a_copy("project_loom", "System", at(20))
        },
        a_copy("project_loom", "Hedy", at(30)),
    ];
    for summary in &kept {
        remembered(catalog, summary).await;
    }

    // expect: each reads back as it was kept
    let mut newest_first = kept.to_vec();
    newest_first.reverse();
    assert_eq!(copies_of(catalog, "project_loom").await, newest_first);
}

pub async fn a_copy_remembered_again_is_kept_as_it_stands_now(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: a copy kept
    let made = a_copy("project_loom", "For Lena", at(10));
    remembered(catalog, &made).await;

    // when: it is remembered again, renamed and extended
    let changed = ReadingCopySummary {
        name: ReadingCopyName::new("For Lena, again").expect("a plain name is fine"),
        times: Times {
            open_until: None,
            deleted_on: None,
        },
        ..made
    };
    remembered(catalog, &changed).await;

    // then: it is listed once, as it now stands
    assert_eq!(copies_of(catalog, "project_loom").await, vec![changed]);
}

pub async fn a_forgotten_copy_is_no_longer_listed(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: two copies of a project
    let forgotten = a_copy("project_loom", "For Lena", at(10));
    let staying = a_copy("project_loom", "For Ada", at(20));
    remembered(catalog, &forgotten).await;
    remembered(catalog, &staying).await;

    // when: one is forgotten, and a copy never kept as well
    for copy in [forgotten.copy, ReadingCopyId::generate(at(40))] {
        catalog
            .forget(&copy)
            .await
            .expect("forgetting should succeed");
    }

    // then: only the other one is listed
    assert_eq!(copies_of(catalog, "project_loom").await, vec![staying]);
}

pub async fn copies_due_for_deletion_come_earliest_first_and_no_more_than_asked(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: copies deleted on different days, one kept for good, and one of another project
    let deleted_on = |copy: ReadingCopySummary, day: Option<i64>| ReadingCopySummary {
        times: Times {
            open_until: None,
            deleted_on: day.map(|day| at(0) + Duration::days(day)),
        },
        ..copy
    };
    let third = deleted_on(a_copy("project_loom", "Third", at(1)), Some(30));
    let first = deleted_on(a_copy("project_loom", "First", at(2)), Some(10));
    let second = deleted_on(a_copy("project_other", "Second", at(3)), Some(20));
    let later = deleted_on(a_copy("project_loom", "Later", at(4)), Some(40));
    let kept = deleted_on(a_copy("project_loom", "Kept", at(5)), None);
    for summary in [&third, &first, &second, &later, &kept] {
        remembered(catalog, summary).await;
    }
    let due = |day: i64, at_most: u64| async move {
        catalog
            .due_for_deletion(at(0) + Duration::days(day), at_most)
            .await
            .expect("asking should succeed")
    };

    // expect: by day 30, those due then or earlier, of every project, the earliest first
    assert_eq!(due(30, 10).await, vec![first.copy, second.copy, third.copy]);
    // and: no more than asked
    assert_eq!(due(30, 2).await, vec![first.copy, second.copy]);
    // and: none before the first is due
    assert_eq!(due(9, 10).await, vec![]);
}

pub async fn the_copies_an_account_made_are_found_by_it_and_no_others(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: two copies Hedy made in two projects, one Ada made, and one the system made
    let hedys = a_copy("project_loom", "For Lena", at(10));
    let hedys_other = a_copy("project_weft", "For Ada", at(20));
    let adas = ReadingCopySummary {
        made_by: Agent::Account(AccountId::from("account_ada")),
        ..a_copy("project_loom", "For Bo", at(30))
    };
    let the_systems = ReadingCopySummary {
        made_by: Agent::System,
        ..a_copy("project_loom", "For Grace", at(40))
    };
    for summary in [&hedys, &hedys_other, &adas, &the_systems] {
        remembered(catalog, summary).await;
    }

    // when: the copies Hedy made are asked for
    let mut made = catalog
        .made_by(&AccountId::from("account_hedy"))
        .await
        .expect("asking should succeed");
    made.sort();

    // then: both of hers are found, and no others
    let mut hers = vec![hedys.copy, hedys_other.copy];
    hers.sort();
    assert_eq!(made, hers);
    // and: an account that made none finds none
    assert_eq!(
        catalog
            .made_by(&AccountId::from("account_bo"))
            .await
            .expect("asking should succeed"),
        vec![]
    );
}

pub async fn every_reading_copy_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl ReadingCopyCatalog>,
) {
    // given: three reading copies of two projects
    let kept = [
        a_copy("project_loom", "For Lena", at(30)),
        a_copy("project_loom", "For Hedy", at(10)),
        a_copy("project_other", "Elsewhere", at(20)),
    ];
    for summary in &kept {
        remembered(catalog, summary).await;
    }
    let mut in_order: Vec<ReadingCopyId> = kept.iter().map(|summary| summary.copy).collect();
    in_order.sort_by_key(ReadingCopyId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(catalog.count().await.expect("counting should succeed"), 3);
}

macro_rules! copies_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::copies_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! copies_conformance_tests {
    ($workbench:ty) => {
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            every_reading_copy_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            a_project_with_no_copies_lists_none
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            the_copies_of_a_project_are_listed_newest_first
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            a_copy_reads_back_as_it_was_kept_whoever_made_it_and_whatever_it_holds
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            a_copy_remembered_again_is_kept_as_it_stands_now
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            a_forgotten_copy_is_no_longer_listed
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            copies_due_for_deletion_come_earliest_first_and_no_more_than_asked
        );
        $crate::copies_suite::copies_conformance_case!(
            $workbench,
            the_copies_an_account_made_are_found_by_it_and_no_others
        );
    };
}

pub(crate) use {copies_conformance_case, copies_conformance_tests};
