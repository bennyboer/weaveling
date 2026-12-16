use std::sync::Arc;

use blocks_core::{
    ADDRESS_LINK_LASTS, AddressDigest, AddressLinkMailing, BlockedBy, BlockedFrom, BlockedSubject,
    BlocksError, ListedSubject, ProjectLink,
};
use email::EmailAddress;
use eventsourcing::AccountId;
use mailing::FakeMailbox;
use speech::Language;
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
    let token = wired.blocks.address_link_token_for(&lena());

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
        .blocks_of_address(wired.blocks.address_link_token_for(&bos()).as_str())
        .await
        .expect("bo's link leads to his blocks")
        .remove(0);
    let lenas = wired.blocks.address_link_token_for(&lena());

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
    let token = wired.blocks.address_link_token_for(&lena());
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
            .blocks_of_address(wired.blocks.address_link_token_for(&lena()).as_str())
            .await
            .expect("a new link leads to her blocks")
            .len(),
        1
    );
}

/// Blocks mailing links to what an address blocks into a mailbox the test reads.
fn mailing_into(wired: Wired) -> (Wired, Arc<FakeMailbox>) {
    let mailbox = Arc::new(FakeMailbox::default());
    let blocks = wired
        .blocks
        .clone()
        .mailing_address_links(AddressLinkMailing::through(
            mailbox.clone(),
            "https://weaveling.example",
        ));

    (Wired { blocks, ..wired }, mailbox)
}

/// The token of the link in the last mail sent to the address.
fn the_token_mailed_to(mailbox: &FakeMailbox, address: &str) -> String {
    let mail = mailbox
        .sent_to(address)
        .pop()
        .expect("a link should have been mailed");
    let (_, after) = mail
        .body
        .split_once("/blocked/address#")
        .expect("the mail leads to the page");

    after
        .split_whitespace()
        .next()
        .expect("the token follows")
        .to_owned()
}

#[tokio::test]
async fn the_link_mailed_to_an_address_leads_to_what_it_blocks_and_one_is_mailed_whatever_it_blocks()
 {
    // given: lena's address blocking the loom, bo's blocking nothing, and blocks that mail
    let (wired, mailbox) = crate::address_links::mailing_into(wiring::a_workbench().await);
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;

    // when: a link is asked for each address
    for address in ["lena@example.org", "bo@example.org"] {
        wired
            .blocks
            .ask_address_link(address, Language::English)
            .await
            .expect("a link is asked for");
    }

    // then: each address is mailed a link
    assert_eq!(mailbox.sent_to("bo@example.org").len(), 1);
    // and: lena's leads to the loom
    let token = crate::address_links::the_token_mailed_to(&mailbox, "lena@example.org");
    assert_eq!(
        crate::address_links::listed_through(&wired, &token)
            .await
            .len(),
        1
    );
}

#[tokio::test]
async fn asking_too_often_for_one_address_is_held_back_and_no_more_is_mailed() {
    // given: blocks that mail, and three links asked for lena's address
    let (wired, mailbox) = crate::address_links::mailing_into(wiring::a_workbench().await);
    for _ in 0..3 {
        wired
            .blocks
            .ask_address_link("lena@example.org", Language::English)
            .await
            .expect("a link is asked for");
    }

    // when: a fourth is asked for her, and one for bo
    let fourth = wired
        .blocks
        .ask_address_link("lena@example.org", Language::English)
        .await;
    let bos = wired
        .blocks
        .ask_address_link("bo@example.org", Language::English)
        .await;

    // then: hers is held back, and only three went out to her
    assert!(matches!(fourth, Err(BlocksError::TriesHeldBack { .. })));
    assert_eq!(mailbox.sent_to("lena@example.org").len(), 3);
    // and: bo's is not held back by hers
    assert!(bos.is_ok(), "each address is counted on its own");
}

#[tokio::test]
async fn what_is_no_address_is_refused_and_nothing_is_mailed() {
    // given: blocks that mail
    let (wired, mailbox) = crate::address_links::mailing_into(wiring::a_workbench().await);

    // when: a link is asked for what is no address
    let asked = wired
        .blocks
        .ask_address_link("lena at example", Language::English)
        .await;

    // then: it is refused, and nothing is mailed
    assert!(matches!(asked, Err(BlocksError::AddressUnreadable)));
    assert!(mailbox.sent_to("lena at example").is_empty());
}

#[tokio::test]
async fn an_address_blocking_mail_from_the_instance_finds_it_through_its_link_and_lifts_it() {
    // given: lena's address blocking mail from the instance, and the loom from inviting it
    let wired = wiring::a_workbench().await;
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(&lena(), &wired.address_key),
            BlockedSubject::Instance,
            BlockedFrom::Mailing,
        )
        .await
        .expect("the instance is blocked from mailing");
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;
    let token = wired.blocks.address_link_token_for(&lena());

    // then: her link lists both, the instance from mailing
    let listed = wired
        .blocks
        .blocks_of_address(token.as_str())
        .await
        .expect("the link leads to her blocks");
    let no_mail = listed
        .iter()
        .find(|block| block.subject == ListedSubject::Instance)
        .expect("the instance is listed");
    assert_eq!(no_mail.from, BlockedFrom::Mailing);
    assert_eq!(listed.len(), 2);

    // when: mail is allowed again through it
    wired
        .blocks
        .lift_for_address(token.as_str(), &no_mail.id.to_string())
        .await
        .expect("her block is lifted");

    // then: only the loom is left
    assert_eq!(
        crate::address_links::listed_through(&wired, token.as_str())
            .await
            .len(),
        1
    );
}

#[tokio::test]
async fn a_project_is_blocked_only_from_inviting_and_the_instance_only_from_mailing() {
    // given: blocks knowing the loom
    let wired = wiring::a_workbench().await;

    // expect: the loom from mailing, and the instance from inviting, are refused, for an account and an address
    for (subject, from) in [
        (
            BlockedSubject::Project(ProjectLink::from(THE_LOOM)),
            BlockedFrom::Mailing,
        ),
        (BlockedSubject::Instance, BlockedFrom::Inviting),
    ] {
        assert!(matches!(
            wired.blocks.block(subject.clone(), from, &ada()).await,
            Err(BlocksError::NotBlockable)
        ));
        assert!(matches!(
            wired
                .blocks
                .block_for_address(
                    None,
                    &AddressDigest::of(&lena(), &wired.address_key),
                    subject,
                    from,
                )
                .await,
            Err(BlocksError::NotBlockable)
        ));
    }
}

#[tokio::test]
async fn an_address_that_signs_up_finds_its_blocks_with_the_account_and_blocks_as_it_from_then_on()
{
    // given: lena's address blocking the loom
    let wired = wiring::a_workbench().await;
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;

    // when: lena signs up with that address
    crate::address_links::lena_signs_up(&wired).await;

    // then: her account blocks the loom
    assert_eq!(crate::address_links::lenas_account_blocks(&wired).await, 1);
    // when: her address blocks the instance from mailing it, as from the line at the end of a mail
    wired
        .blocks
        .block_for_address(
            None,
            &AddressDigest::of(&lena(), &wired.address_key),
            BlockedSubject::Instance,
            BlockedFrom::Mailing,
        )
        .await
        .expect("the instance is blocked from mailing");

    // then: that block is her account's too, shown where her account finds its blocks
    assert_eq!(crate::address_links::lenas_account_blocks(&wired).await, 2);
    // and: her address's link leads to the same blocks, lifted there for her account
    let token = wired.blocks.address_link_token_for(&lena());
    assert_eq!(
        crate::address_links::listed_through(&wired, token.as_str())
            .await
            .len(),
        2
    );
}

#[tokio::test]
async fn an_address_whose_account_was_deleted_blocks_as_itself_again_and_anew() {
    // given: lena's address blocking the loom, her account signed up and then deleted
    let wired = wiring::a_workbench().await;
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;
    crate::address_links::lena_signs_up(&wired).await;
    wired
        .blocks
        .forget_account_address(None, &AccountId::from("account_lena"), clock::at(1_000))
        .await
        .expect("her address is forgotten");
    wired
        .blocks
        .sweep_blocker(&BlockedBy::Account(AccountId::from("account_lena")))
        .await
        .expect("her blocks are swept");

    // when: the address blocks the loom once more
    crate::address_links::the_address_blocks(&wired, &lena(), THE_LOOM).await;

    // then: it blocks it as itself again
    assert_eq!(
        crate::address_links::listed_through(
            &wired,
            wired.blocks.address_link_token_for(&lena()).as_str()
        )
        .await
        .len(),
        1,
        "the account's block forgotten let go of its key, or the loom could never be blocked again"
    );
    assert_eq!(crate::address_links::lenas_account_blocks(&wired).await, 0);
}

async fn lena_signs_up(wired: &Wired) {
    wired
        .blocks
        .remember_account_address(
            None,
            &AccountId::from("account_lena"),
            &AddressDigest::of(&lena(), &wired.address_key),
        )
        .await
        .expect("her address is remembered");
}

async fn lenas_account_blocks(wired: &Wired) -> usize {
    wired
        .blocks
        .blocks_of(&eventsourcing::Agent::Account(AccountId::from(
            "account_lena",
        )))
        .await
        .expect("listed")
        .len()
}
