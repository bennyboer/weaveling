use blocks_core::{
    ADDRESS_LINK_LASTS, AddressDigest, BlockedFrom, BlockedSubject, BlocksError, ListedSubject,
    ProjectLink,
};
use email::EmailAddress;
use time::Duration;

use crate::wiring;
use crate::wiring::{THE_LOOM, THE_SHED, Wired, ada};

fn lena() -> EmailAddress {
    EmailAddress::new("lena@example.org").expect("an address is fine")
}

fn bos() -> EmailAddress {
    EmailAddress::new("bo@example.org").expect("an address is fine")
}

/// An address keeping a project from inviting it, known by its digest alone.
async fn the_address_blocks(wired: &Wired, address: &EmailAddress, project: &str) {
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(address, &wired.address_key),
            BlockedSubject::Project(ProjectLink::from(project)),
            BlockedFrom::Inviting,
        )
        .await
        .expect("a known project is blocked");
}

async fn listed_through(wired: &Wired, token: &str) -> Vec<ListedSubject> {
    wired
        .blocks
        .blocks_of_address(token)
        .await
        .expect("the link leads to the address's blocks")
        .into_iter()
        .map(|block| block.subject)
        .collect()
}

fn the_shed() -> ListedSubject {
    ListedSubject::Project {
        id: ProjectLink::from(THE_SHED),
        name: Some("The Shed".to_owned()),
    }
}

#[tokio::test]
async fn a_link_lists_what_its_address_blocks_and_lifts_it() {
    // given: lena's address blocking the loom and the shed, and ada blocking the loom herself
    let wired = wiring::a_workbench().await;
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;
    crate::address_links::the_address_blocks(&wired, &lena(), THE_SHED).await;
    wired
        .blocks
        .block(
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("ada blocks the loom");
    let token = wired.blocks.address_link_for(&lena());

    // when: her link lists what her address blocks
    let listed = wired
        .blocks
        .blocks_of_address(token.as_str())
        .await
        .expect("the link leads to her blocks");

    // then: both projects are listed by name, and nothing of ada's
    assert_eq!(listed.len(), 2);

    // when: the loom is allowed again through it
    let the_loom = listed
        .iter()
        .find(|block| block.subject != crate::address_links::the_shed())
        .expect("the loom is listed");
    wired
        .blocks
        .lift_for_address(token.as_str(), &the_loom.id.to_string())
        .await
        .expect("her block is lifted");

    // then: only the shed is left for her
    assert_eq!(
        crate::address_links::listed_through(&wired, token.as_str()).await,
        [crate::address_links::the_shed()]
    );
    // and: ada still blocks the loom
    assert_eq!(
        wired.blocks.blocks_of(&ada()).await.expect("listed").len(),
        1
    );
}

#[tokio::test]
async fn a_link_lifts_no_block_of_another_address_or_of_an_account() {
    // given: bo's address and ada blocking the loom, and a link for lena's address
    let wired = wiring::a_workbench().await;
    crate::address_links::the_address_blocks(&wired, &bos(), THE_LOOM).await;
    let adas = wired
        .blocks
        .block(
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Inviting,
            &ada(),
        )
        .await
        .expect("ada blocks the loom");
    let bos_block = wired
        .blocks
        .blocks_of_address(wired.blocks.address_link_for(&bos()).as_str())
        .await
        .expect("bo's link leads to his blocks")
        .remove(0);
    let lenas = wired.blocks.address_link_for(&lena());

    // expect: lena's link lists nothing, and finds neither block there to lift
    assert_eq!(
        crate::address_links::listed_through(&wired, lenas.as_str()).await,
        []
    );
    let adas = match adas {
        blocks_core::Blocking::Made(block) | blocks_core::Blocking::Found(block) => block,
    };
    for block in [bos_block.id, adas.id] {
        assert!(matches!(
            wired
                .blocks
                .lift_for_address(lenas.as_str(), &block.to_string())
                .await,
            Err(BlocksError::BlockNotThere)
        ));
    }
}

#[tokio::test]
async fn a_link_run_out_or_not_whole_leads_nowhere() {
    // given: lena's address blocking the loom, and her link
    let wired = wiring::a_workbench().await;
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;
    let token = wired.blocks.address_link_for(&lena());
    let block = wired
        .blocks
        .blocks_of_address(token.as_str())
        .await
        .expect("the link leads to her blocks")
        .remove(0);

    // when: the day it lasts is over
    wired
        .clock
        .set(clock::at(1_000) + ADDRESS_LINK_LASTS + Duration::SECOND);

    // then: it neither lists nor lifts, and neither does one cut short
    let cut_short = &token.as_str()[..token.as_str().len() - 2];
    for presented in [token.as_str(), cut_short] {
        assert!(matches!(
            wired.blocks.blocks_of_address(presented).await,
            Err(BlocksError::LinkNowhere)
        ));
        assert!(matches!(
            wired
                .blocks
                .lift_for_address(presented, &block.id.to_string())
                .await,
            Err(BlocksError::LinkNowhere)
        ));
    }
    // and: the block still holds
    assert_eq!(
        wired
            .blocks
            .blocks_of_address(wired.blocks.address_link_for(&lena()).as_str())
            .await
            .expect("a new link leads to her blocks")
            .len(),
        1
    );
}
