use guests_core::{CatalogError, ProjectLink, ProjectNameCatalog};
use time::OffsetDateTime;
use transacting::{Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: ProjectNameCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn unreachable(failure: transacting::Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

fn the_loom() -> ProjectLink {
    ProjectLink::from("project_loom")
}

fn at(seconds: i64) -> OffsetDateTime {
    clock::at(seconds)
}

/// Keeps a project's name at a version, in a transaction of its own, as a listener does.
async fn named<W: Workbench>(bench: &W, project: &ProjectLink, name: &str, version: u64) {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .catalog()
            .remember(transaction, project, name, version)
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(unreachable))
    .expect("keeping a project's name should succeed");
}

/// Forgets a deleted project's name, in a transaction of its own.
async fn deleted<W: Workbench>(bench: &W, project: &ProjectLink, when: i64) {
    transacting::retrying!(bench.transactions(), |transaction| {
        bench
            .catalog()
            .forget(transaction, project, at(when))
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(unreachable))
    .expect("forgetting a project's name should succeed");
}

async fn name_of<W: Workbench>(bench: &W, project: &ProjectLink) -> Option<String> {
    bench
        .catalog()
        .name_of(project)
        .await
        .expect("asking should succeed")
}

pub async fn a_project_goes_by_the_name_told_at_its_newest_version<W: Workbench>(bench: &W) {
    // given: the loom started, then renamed twice, the second renaming heard before the first
    named(bench, &the_loom(), "The Loom", 1).await;
    named(bench, &the_loom(), "The Great Loom", 3).await;
    named(bench, &the_loom(), "Loom", 2).await;

    // expect: it goes by the name told at the newest version, and a project never heard of by none
    assert_eq!(
        name_of(bench, &the_loom()).await.as_deref(),
        Some("The Great Loom")
    );
    assert_eq!(
        name_of(bench, &ProjectLink::from("project_weft")).await,
        None
    );
}

pub async fn a_deleted_project_s_name_is_forgotten_and_a_late_one_brings_it_not_back<
    W: Workbench,
>(
    bench: &W,
) {
    // given: the loom named
    named(bench, &the_loom(), "The Loom", 1).await;

    // when: it is deleted, and a renaming is heard only then
    deleted(bench, &the_loom(), 1_000).await;
    named(bench, &the_loom(), "The Great Loom", 2).await;

    // then: it goes by no name
    assert_eq!(name_of(bench, &the_loom()).await, None);
}

pub async fn old_tombstones_are_let_go_the_oldest_first<W: Workbench>(bench: &W) {
    // given: two projects deleted, the loom first
    deleted(bench, &the_loom(), 1_000).await;
    deleted(bench, &ProjectLink::from("project_weft"), 2_000).await;

    // when: the tombstones laid before both are let go, one at a time
    let forgotten = transacting::retrying!(bench.transactions(), |transaction| {
        let forgotten = bench
            .catalog()
            .forget_tombstones_laid_before(transaction, at(3_000), 1)
            .await
            .map_err(Tried::Refused)?;

        Ok(forgotten)
    })
    .map_err(|tried: Tried<_>| tried.answered(unreachable))
    .expect("letting go of tombstones should succeed");

    // then: the loom's alone is let go, so a name heard later is kept again
    assert_eq!(forgotten, 1);
    named(bench, &the_loom(), "The Loom", 3).await;
    named(bench, &ProjectLink::from("project_weft"), "The Weft", 3).await;
    assert_eq!(
        name_of(bench, &the_loom()).await.as_deref(),
        Some("The Loom")
    );
    assert_eq!(
        name_of(bench, &ProjectLink::from("project_weft")).await,
        None
    );
}

macro_rules! project_names_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::project_names_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::project_names_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! project_names_conformance_tests {
    ($workbench:ty) => {
        $crate::project_names_suite::project_names_conformance_case!(
            $workbench,
            a_project_goes_by_the_name_told_at_its_newest_version
        );
        $crate::project_names_suite::project_names_conformance_case!(
            $workbench,
            a_deleted_project_s_name_is_forgotten_and_a_late_one_brings_it_not_back
        );
        $crate::project_names_suite::project_names_conformance_case!(
            $workbench,
            old_tombstones_are_let_go_the_oldest_first
        );
    };
}

pub(crate) use {project_names_conformance_case, project_names_conformance_tests};
