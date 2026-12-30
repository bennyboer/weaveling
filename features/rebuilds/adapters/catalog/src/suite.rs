use rebuilds_core::{CatalogError, RebuildCatalog};
use rebuilds_support::{ListRebuildDTO, Standing, StartedBy};
use transactions::{Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: RebuildCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Catalog> {
        Committing {
            catalog: self.catalog(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

pub struct Committing<'a, C> {
    catalog: &'a C,
    transactions: &'a dyn Transactions,
}

impl<C: RebuildCatalog> Committing<'_, C> {
    pub fn catalog(&self) -> &C {
        self.catalog
    }

    pub async fn keep(&self, rebuild: &ListRebuildDTO) {
        transactions::retrying!(self.transactions, |transaction| {
            self.catalog
                .keep(transaction, rebuild)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping a list's rebuild should succeed");
    }
}

fn a_rebuild(feature: &str, list: &str, standing: Standing, changes: u64) -> ListRebuildDTO {
    ListRebuildDTO {
        list: list.to_owned(),
        listeners: vec![format!("keep-{list}")],
        feature: feature.to_owned(),
        shape_kept: Some(1),
        shape_wanted: 2,
        standing,
        started_at: None,
        started_by: StartedBy::Nobody,
        finished_at: None,
        moved_at: None,
        done: changes,
        about: 100,
        failed: vec!["scene_1".to_owned()],
        failures: 1,
        changes,
    }
}

pub async fn a_list_rebuild_is_kept_whole<C: RebuildCatalog>(bench: &Committing<'_, C>) {
    // given: a rebuild an operator started, waiting for a restatement
    let rebuild = ListRebuildDTO {
        started_by: StartedBy::Operator {
            account: "account_1".to_owned(),
        },
        ..a_rebuild(
            "scenes",
            "catalogue-scene",
            Standing::Waiting {
                owner: "projects".to_owned(),
            },
            3,
        )
    };

    // when: it is kept
    bench.keep(&rebuild).await;

    // then: it is found whole by its name
    let kept = bench
        .catalog()
        .of("catalogue-scene")
        .await
        .expect("finding should succeed");
    assert_eq!(kept, Some(rebuild));
    // and: a list no feature told of has nothing
    assert_eq!(
        bench
            .catalog()
            .of("catalogue-idea")
            .await
            .expect("finding should succeed"),
        None
    );
}

pub async fn a_later_change_replaces_an_earlier_one<C: RebuildCatalog>(bench: &Committing<'_, C>) {
    // given: a list's rebuild running
    bench
        .keep(&a_rebuild(
            "scenes",
            "catalogue-scene",
            Standing::Running,
            4,
        ))
        .await;

    // when: it changes to up to date later
    let later = a_rebuild("scenes", "catalogue-scene", Standing::UpToDate, 5);
    bench.keep(&later).await;

    // then: what changed later is kept
    assert_eq!(
        bench
            .catalog()
            .of("catalogue-scene")
            .await
            .expect("finding should succeed"),
        Some(later)
    );
}

pub async fn a_change_heard_late_changes_nothing<C: RebuildCatalog>(bench: &Committing<'_, C>) {
    // given: a list's rebuild up to date
    let newer = a_rebuild("scenes", "catalogue-scene", Standing::UpToDate, 9);
    bench.keep(&newer).await;

    // when: a change from before is heard late, and one counted the same again
    bench
        .keep(&a_rebuild(
            "scenes",
            "catalogue-scene",
            Standing::Running,
            8,
        ))
        .await;
    bench
        .keep(&a_rebuild(
            "scenes",
            "catalogue-scene",
            Standing::Running,
            9,
        ))
        .await;

    // then: the newer change stays
    assert_eq!(
        bench
            .catalog()
            .of("catalogue-scene")
            .await
            .expect("finding should succeed"),
        Some(newer)
    );
}

pub async fn every_list_is_found_by_its_feature_and_then_its_name<C: RebuildCatalog>(
    bench: &Committing<'_, C>,
) {
    // given: lists of scenes and ideas, changed in no order
    for (feature, list) in [
        ("scenes", "scenes-remember-projects"),
        ("ideas", "catalogue-idea"),
        ("scenes", "catalogue-scene"),
    ] {
        bench
            .keep(&a_rebuild(feature, list, Standing::UpToDate, 1))
            .await;
    }

    // when: every list is asked for
    let all = bench.catalog().all().await.expect("finding should succeed");

    // then: they come by feature, then by name
    let order: Vec<(&str, &str)> = all
        .iter()
        .map(|rebuild| (rebuild.feature.as_str(), rebuild.list.as_str()))
        .collect();
    assert_eq!(
        order,
        vec![
            ("ideas", "catalogue-idea"),
            ("scenes", "catalogue-scene"),
            ("scenes", "scenes-remember-projects"),
        ]
    );
}

pub async fn lists_rebuilt_now_or_waiting_are_counted_as_running<C: RebuildCatalog>(
    bench: &Committing<'_, C>,
) {
    // given: one list running, one waiting and one up to date
    bench
        .keep(&a_rebuild(
            "scenes",
            "catalogue-scene",
            Standing::Running,
            1,
        ))
        .await;
    bench
        .keep(&a_rebuild(
            "scenes",
            "scenes-remember-projects",
            Standing::Waiting {
                owner: "projects".to_owned(),
            },
            1,
        ))
        .await;
    bench
        .keep(&a_rebuild("ideas", "catalogue-idea", Standing::UpToDate, 1))
        .await;

    // when: those running are counted
    let running = bench
        .catalog()
        .running()
        .await
        .expect("counting should succeed");

    // then: the running and the waiting count
    assert_eq!(running, 2);
}

macro_rules! conformance_case {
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

macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::suite::conformance_case!($workbench, a_list_rebuild_is_kept_whole);
        $crate::suite::conformance_case!($workbench, a_later_change_replaces_an_earlier_one);
        $crate::suite::conformance_case!($workbench, a_change_heard_late_changes_nothing);
        $crate::suite::conformance_case!(
            $workbench,
            every_list_is_found_by_its_feature_and_then_its_name
        );
        $crate::suite::conformance_case!(
            $workbench,
            lists_rebuilt_now_or_waiting_are_counted_as_running
        );
    };
}

pub(crate) use conformance_case;
pub(crate) use conformance_tests;
