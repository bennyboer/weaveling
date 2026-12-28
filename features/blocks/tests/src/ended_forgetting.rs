use blocks_core::{AddressDigest, BlockId, BlockedFrom, BlockedSubject, KIND, ProjectLink};
use clock::Clock;
use email::EmailAddress;
use eventsourcing::{AggregateId, ENDED_KEPT_FOR, EventStore, Version};
use time::Duration;

use crate::wiring;
use crate::wiring::{THE_LOOM, Wired, ada};

fn lena() -> EmailAddress {
    EmailAddress::new("lena@example.org").expect("an address is fine")
}

/// Lena's address blocking the loom, then lifting it through her link; the block's id.
async fn lena_blocked_and_lifted_the_loom(wired: &Wired) -> BlockId {
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(&lena(), &wired.address_key),
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
        )
        .await
        .expect("a known project is blocked");
    let token = wired.blocks.address_link_token_for(&lena());
    let block = wired
        .blocks
        .blocks_of_address(token.as_str())
        .await
        .expect("the link leads to her blocks")
        .remove(0)
        .id;
    wired
        .blocks
        .lift_for_address(token.as_str(), &block.to_string())
        .await
        .expect("her block is lifted");

    block
}

async fn events_of(wired: &Wired, block: &BlockId) -> usize {
    wired
        .events
        .read_from(None, &AggregateId::from(block), KIND, Version::of(1))
        .await
        .expect("reading should succeed")
        .len()
}

async fn days_later(wired: &Wired, after: Duration) {
    wired.clock.set(clock::at(1_000) + after);
}

async fn forgotten(wired: &Wired) -> u64 {
    wired
        .blocks
        .forget_ended_blocks(wired.clock.now() - ENDED_KEPT_FOR, 100)
        .await
        .expect("forgetting should succeed")
}

#[tokio::test]
async fn an_address_block_lifted_long_enough_ago_is_forgotten_whole() {
    // given: lena's address blocking the loom, then lifting it
    let wired = wiring::a_workbench().await;
    let block = crate::ended_forgetting::lena_blocked_and_lifted_the_loom(&wired).await;

    // when: the chore runs a day before the time is up
    crate::ended_forgetting::days_later(&wired, ENDED_KEPT_FOR - Duration::DAY).await;
    crate::ended_forgetting::forgotten(&wired).await;

    // then: the block is still kept
    assert!(crate::ended_forgetting::events_of(&wired, &block).await > 0);

    // when: it runs once the time is up
    crate::ended_forgetting::days_later(&wired, ENDED_KEPT_FOR + Duration::DAY).await;
    let looked_at = crate::ended_forgetting::forgotten(&wired).await;

    // then: its events are gone
    assert_eq!(looked_at, 1);
    assert_eq!(
        crate::ended_forgetting::events_of(&wired, &block).await,
        0,
        "the digest is in the events, and nobody can lift or name the block any more"
    );
    // and: nothing is due any more
    assert_eq!(crate::ended_forgetting::forgotten(&wired).await, 0);
    // and: the address may block the loom anew, its claim released
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(&lena(), &wired.address_key),
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
        )
        .await
        .expect("the loom is blocked anew");
    assert_eq!(
        wired
            .blocks
            .blocks_of_address(wired.blocks.address_link_token_for(&lena()).as_str())
            .await
            .expect("the link leads to her blocks")
            .len(),
        1
    );
}

#[tokio::test]
async fn an_address_block_blocked_again_after_its_lift_is_kept() {
    // given: lena's address blocking the loom, lifting it, then blocking it again
    let wired = wiring::a_workbench().await;
    let block = crate::ended_forgetting::lena_blocked_and_lifted_the_loom(&wired).await;
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(&lena(), &wired.address_key),
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
        )
        .await
        .expect("the loom is blocked again");

    // when: the chore runs long after the lift
    crate::ended_forgetting::days_later(&wired, ENDED_KEPT_FOR + Duration::DAY).await;
    let looked_at = crate::ended_forgetting::forgotten(&wired).await;

    // then: nothing was due, and the block holds
    assert_eq!(looked_at, 0);
    assert!(crate::ended_forgetting::events_of(&wired, &block).await > 0);
}

#[tokio::test]
async fn an_account_block_lifted_long_ago_is_forgotten_whole_too() {
    // given: ada blocking the loom, then allowing it again
    let wired = wiring::a_workbench().await;
    let blocks_core::Blocking::Made(made) = wired
        .blocks
        .block(
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("a known project is blocked")
    else {
        panic!("the block should have been made");
    };
    wired
        .blocks
        .lift(&made.id.to_string(), &ada())
        .await
        .expect("her block is lifted");

    // when: the chore runs long after
    crate::ended_forgetting::days_later(&wired, ENDED_KEPT_FOR + Duration::DAY).await;
    let looked_at = crate::ended_forgetting::forgotten(&wired).await;

    // then: its events are gone
    assert_eq!(looked_at, 1);
    assert_eq!(
        crate::ended_forgetting::events_of(&wired, &made.id).await,
        0
    );
}
