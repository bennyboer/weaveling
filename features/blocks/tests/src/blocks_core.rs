use blocks_core::{
    BlockedFrom, BlockedSubject, Blocking, BlocksError, ListedBlock, ListedSubject, ProjectLink,
};
use eventsourcing::{Agent, GuestId};

use crate::wiring;
use crate::wiring::{THE_LOOM, THE_SHED, ada, grace};

fn the_loom() -> ListedSubject {
    ListedSubject::Project {
        id: ProjectLink::from(THE_LOOM),
        name: Some("The Loom".to_owned()),
    }
}

fn project(id: &str) -> BlockedSubject {
    BlockedSubject::Project(ProjectLink::from(id))
}

fn listed(blocks: &[ListedBlock]) -> Vec<ListedSubject> {
    blocks.iter().map(|block| block.subject.clone()).collect()
}

/// The block asked for, made by asking.
fn made(blocking: Blocking) -> ListedBlock {
    match blocking {
        Blocking::Made(block) => block,
        Blocking::Found(_) => panic!("the block should have been made by asking"),
    }
}

/// The block asked for, found active already.
fn found(blocking: Blocking) -> ListedBlock {
    match blocking {
        Blocking::Found(block) => block,
        Blocking::Made(_) => panic!("the block should have been found active already"),
    }
}

#[tokio::test]
async fn an_account_keeps_a_project_from_inviting_it_and_finds_it_listed_by_name() {
    // given: blocks knowing the loom
    let wired = wiring::a_workbench().await;

    // when: ada keeps the loom from inviting her
    let blocking = wired
        .blocks
        .block(
            crate::blocks_core::project(THE_LOOM),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("a known project is blocked");

    // then: the block is made by asking, against the loom by its name, from inviting
    let block = crate::blocks_core::made(blocking);
    assert_eq!(block.subject, the_loom());
    assert_eq!(block.from, BlockedFrom::Inviting);
    // and: her blocks list it
    let hers = wired.blocks.blocks_of(&ada()).await.expect("listed");
    assert_eq!(crate::blocks_core::listed(&hers), vec![the_loom()]);
    assert_eq!(hers[0].id, block.id);
}

#[tokio::test]
async fn blocking_a_project_again_finds_the_block_already_there() {
    // given: ada keeping the loom out
    let wired = wiring::a_workbench().await;
    let first = crate::blocks_core::made(
        wired
            .blocks
            .block(
                crate::blocks_core::project(THE_LOOM),
                BlockedFrom::Inviting,
                &ada(),
            )
            .await
            .expect("blocked"),
    );

    // when: she blocks it again
    let again = wired
        .blocks
        .block(
            crate::blocks_core::project(THE_LOOM),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("blocked again");

    // then: it is the same block, found active already, and listed once
    assert_eq!(crate::blocks_core::found(again).id, first.id);
    assert_eq!(
        wired.blocks.blocks_of(&ada()).await.expect("listed").len(),
        1
    );
}

#[tokio::test]
async fn only_a_project_known_and_not_deleted_is_blocked() {
    // given: blocks knowing the loom, and the shed deleted
    let wired = wiring::a_workbench().await;
    wiring::deleted(&wired, THE_SHED).await;

    // expect: a project never heard of is not there
    assert!(matches!(
        wired
            .blocks
            .block(
                crate::blocks_core::project("project_nowhere"),
                BlockedFrom::Inviting,
                &ada()
            )
            .await,
        Err(BlocksError::ProjectNotThere)
    ));
    // and: neither is one deleted
    assert!(matches!(
        wired
            .blocks
            .block(
                crate::blocks_core::project(THE_SHED),
                BlockedFrom::Inviting,
                &ada()
            )
            .await,
        Err(BlocksError::ProjectNotThere)
    ));
    // and: nothing is listed
    assert!(
        wired
            .blocks
            .blocks_of(&ada())
            .await
            .expect("listed")
            .is_empty()
    );
}

#[tokio::test]
async fn a_block_lifted_leaves_the_list_and_blocking_again_makes_it_active_again() {
    // given: ada keeping the loom out
    let wired = wiring::a_workbench().await;
    let block = crate::blocks_core::made(
        wired
            .blocks
            .block(
                crate::blocks_core::project(THE_LOOM),
                BlockedFrom::Inviting,
                &ada(),
            )
            .await
            .expect("blocked"),
    );

    // when: she lifts it
    wired
        .blocks
        .lift(&block.id.to_string(), &ada())
        .await
        .expect("her block is lifted");

    // then: it leaves her list
    assert!(
        wired
            .blocks
            .blocks_of(&ada())
            .await
            .expect("listed")
            .is_empty()
    );
    // when: she blocks the loom again
    let again = wired
        .blocks
        .block(
            crate::blocks_core::project(THE_LOOM),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("blocked again");

    // then: the same block is made active again by asking
    assert_eq!(crate::blocks_core::made(again).id, block.id);
    assert_eq!(
        wired.blocks.blocks_of(&ada()).await.expect("listed").len(),
        1
    );
}

#[tokio::test]
async fn each_account_sees_and_lifts_only_its_own_blocks() {
    // given: ada keeping the loom out
    let wired = wiring::a_workbench().await;
    let hers = crate::blocks_core::made(
        wired
            .blocks
            .block(
                crate::blocks_core::project(THE_LOOM),
                BlockedFrom::Inviting,
                &ada(),
            )
            .await
            .expect("blocked"),
    );

    // expect: grace lists none of it
    assert!(
        wired
            .blocks
            .blocks_of(&grace())
            .await
            .expect("listed")
            .is_empty()
    );
    // and: may not lift it, as it is not there for her
    assert!(matches!(
        wired.blocks.lift(&hers.id.to_string(), &grace()).await,
        Err(BlocksError::BlockNotThere)
    ));
    // and: it still holds for ada
    assert_eq!(
        wired.blocks.blocks_of(&ada()).await.expect("listed").len(),
        1
    );
    // and: grace blocking the loom makes a block of her own
    let graces = crate::blocks_core::made(
        wired
            .blocks
            .block(
                crate::blocks_core::project(THE_LOOM),
                BlockedFrom::Inviting,
                &grace(),
            )
            .await
            .expect("blocked"),
    );
    assert_ne!(graces.id, hers.id);
}

#[tokio::test]
async fn a_block_never_made_or_named_wrongly_is_not_there() {
    // given: blocks with nothing blocked
    let wired = wiring::a_workbench().await;

    // expect: lifting a block that never was, or by no id at all, is not there
    for asked in ["block_0190f0a0-0000-7000-8000-000000000000", "nonsense"] {
        assert!(matches!(
            wired.blocks.lift(asked, &ada()).await,
            Err(BlocksError::BlockNotThere)
        ));
    }
}

#[tokio::test]
async fn only_an_account_blocks() {
    // given: blocks knowing the loom
    let wired = wiring::a_workbench().await;

    // expect: without an account, nothing is blocked, lifted or listed
    for agent in [
        Agent::Local,
        Agent::Guest(GuestId::from("guest_1".to_owned())),
    ] {
        assert!(matches!(
            wired
                .blocks
                .block(
                    crate::blocks_core::project(THE_LOOM),
                    BlockedFrom::Inviting,
                    &agent
                )
                .await,
            Err(BlocksError::NoAccount)
        ));
        assert!(matches!(
            wired.blocks.blocks_of(&agent).await,
            Err(BlocksError::NoAccount)
        ));
    }
}
