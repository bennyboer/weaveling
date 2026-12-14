use blocks_core::{KnownProjects, ProjectLink};
use eventsourcing::Version;
use transacting::Transactions;

use crate::wiring;
use crate::wiring::{THE_LOOM, THE_SHED, Wired};

async fn named_at(wired: &Wired, name: &str, version: u64) {
    let mut transaction = wired
        .transactions
        .begin()
        .await
        .expect("a transaction begins");
    wired
        .projects
        .remember(
            &mut transaction,
            &ProjectLink::from(THE_LOOM),
            name,
            Version::of(version),
        )
        .await
        .expect("the name is remembered");
    transaction
        .finish()
        .await
        .expect("the transaction finishes");
}

async fn name_of_the_loom(wired: &Wired) -> Option<String> {
    wired
        .projects
        .named(&ProjectLink::from(THE_LOOM))
        .await
        .expect("the name is read")
}

#[tokio::test]
async fn a_project_is_named_by_its_newest_name_and_an_older_one_heard_late_changes_nothing() {
    // given: the loom known as of its first version
    let wired = wiring::a_workbench().await;

    // when: it is renamed in its third
    named_at(&wired, "The Great Loom", 3).await;
    // and: a name of its second is heard late
    named_at(&wired, "The Small Loom", 2).await;

    // then: it is named by the newest
    assert_eq!(
        name_of_the_loom(&wired).await.as_deref(),
        Some("The Great Loom")
    );
}

#[tokio::test]
async fn a_project_deleted_is_named_no_more_even_by_a_name_heard_late() {
    // given: the loom deleted
    let wired = wiring::a_workbench().await;
    wiring::deleted(&wired, THE_LOOM).await;

    // when: a newer name is heard late
    named_at(&wired, "The Great Loom", 9).await;

    // then: it is not named
    assert_eq!(name_of_the_loom(&wired).await, None);
}

#[tokio::test]
async fn a_name_remembered_in_a_transaction_that_is_dropped_is_gone() {
    // given: blocks knowing the loom
    let wired = wiring::a_workbench().await;

    // when: a newer name is remembered in a transaction that is dropped
    {
        let mut transaction = wired
            .transactions
            .begin()
            .await
            .expect("a transaction begins");
        wired
            .projects
            .remember(
                &mut transaction,
                &ProjectLink::from(THE_LOOM),
                "The Great Loom",
                Version::of(2),
            )
            .await
            .expect("the name is remembered");
    }

    // then: the name kept is the one before
    assert_eq!(name_of_the_loom(&wired).await.as_deref(), Some("The Loom"));
}

#[tokio::test]
async fn the_names_asked_for_at_once_are_those_of_the_projects_known_and_not_deleted() {
    // given: blocks knowing the loom and the shed, the shed deleted
    let wired = wiring::a_workbench().await;
    wiring::deleted(&wired, THE_SHED).await;

    // when: the names of the loom, the shed and one never heard of are asked for at once
    let names = wired
        .projects
        .names_of(&[
            ProjectLink::from(THE_LOOM),
            ProjectLink::from(THE_SHED),
            ProjectLink::from("project_nowhere"),
        ])
        .await
        .expect("the names are read");

    // then: only the loom is named
    assert_eq!(names.len(), 1);
    assert_eq!(
        names.get(&ProjectLink::from(THE_LOOM)).map(String::as_str),
        Some("The Loom")
    );
}
