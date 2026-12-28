use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, Event, EventMetadata, Version,
};

use crate::AddressDigest;
use crate::block::{
    Block, BlockCommand, BlockError, BlockEvent, BlockState, BlockedBy, BlockedFrom,
    BlockedSubject, KIND, ProjectLink,
};

fn a_metadata(version: u64) -> EventMetadata {
    EventMetadata {
        aggregate: AggregateId::from("block_1"),
        kind: KIND,
        version: Version::of(version),
        agent: Agent::System,
        occurred_at: clock::at(1_000),
        is_snapshot: false,
        context: AggregateContext::default(),
    }
}

fn ada() -> AccountId {
    AccountId::from("account_ada".to_owned())
}

fn as_ada() -> Agent {
    Agent::Account(ada())
}

fn the_loom() -> BlockedSubject {
    BlockedSubject::Project(ProjectLink::from("project_loom"))
}

fn ada_keeping_out(subject: BlockedSubject) -> BlockCommand {
    BlockCommand::Block {
        by: BlockedBy::Account(ada()),
        subject,
        from: BlockedFrom::Inviting,
    }
}

fn after(command: BlockCommand, agent: &Agent) -> Block {
    let events = Block::begin(command, agent).expect("the block should be made");
    let mut block =
        Block::from_first(&events[0], &a_metadata(1)).expect("blocking should raise a block");
    for (at, event) in events.iter().enumerate().skip(1) {
        block.apply(event, &a_metadata(at as u64 + 1));
    }

    block
}

fn decided(block: &mut Block, command: BlockCommand, agent: &Agent) -> Vec<BlockEvent> {
    let events = block
        .decide(command, agent)
        .expect("the change should be taken");
    for event in &events {
        block.apply(event, &a_metadata(2));
    }

    events
}

#[test]
fn an_account_blocks_a_project_from_inviting_it() {
    // when: ada blocks the loom from inviting her
    let block = after(ada_keeping_out(the_loom()), &as_ada());

    // then: the block is active, for her, against the loom, from inviting
    assert!(block.is_active());
    assert_eq!(block.by(), &BlockedBy::Account(ada()));
    assert_eq!(block.subject(), &the_loom());
    assert_eq!(block.from(), BlockedFrom::Inviting);
}

#[test]
fn an_account_blocks_only_for_itself() {
    // when: grace blocks the loom for ada
    let grace = Agent::Account(AccountId::from("account_grace".to_owned()));
    let blocking = Block::begin(ada_keeping_out(the_loom()), &grace);

    // then: it is refused
    assert_eq!(blocking, Err(BlockError::NotTheirs));
}

#[test]
fn an_address_blocks_only_through_the_system() {
    // given: an address keeping the loom out
    let by_address = || BlockCommand::Block {
        by: BlockedBy::Address(AddressDigest::kept("digest_lena".to_owned())),
        subject: the_loom(),
        from: BlockedFrom::Inviting,
    };

    // expect: an account cannot block for it
    assert_eq!(
        Block::begin(by_address(), &as_ada()),
        Err(BlockError::NotTheirs)
    );
    // and: the system can
    assert!(after(by_address(), &Agent::System).is_active());
}

#[test]
fn a_block_is_made_before_it_is_lifted_or_forgotten() {
    // expect: lifting or forgetting a block never made is refused
    for command in [BlockCommand::Lift, BlockCommand::Forget] {
        assert_eq!(
            Block::begin(command, &as_ada()),
            Err(BlockError::NotBlockedYet)
        );
    }
}

#[test]
fn a_block_lifted_is_active_no_more_and_may_be_made_again() {
    // given: ada keeping the loom out
    let mut block = after(ada_keeping_out(the_loom()), &as_ada());

    // when: she lifts it
    let lifted = decided(&mut block, BlockCommand::Lift, &as_ada());

    // then: it is lifted
    assert_eq!(lifted, vec![BlockEvent::Lifted]);
    assert_eq!(block.state(), BlockState::Lifted);
    // and: it has ended, for its events to be forgotten in time
    assert!(block.has_ended());
    // when: she blocks the loom again
    let blocked = decided(&mut block, ada_keeping_out(the_loom()), &as_ada());

    // then: it is active again
    assert_eq!(blocked.len(), 1);
    assert!(block.is_active());
    // and: it goes on
    assert!(!block.has_ended());
    // when: it is forgotten
    decided(&mut block, BlockCommand::Forget, &Agent::System);
    // then: it has ended
    assert!(block.has_ended());
}

#[test]
fn blocking_again_or_lifting_again_changes_nothing() {
    // given: ada keeping the loom out
    let mut block = after(ada_keeping_out(the_loom()), &as_ada());

    // expect: blocking it again is not worth an event
    assert_eq!(
        decided(&mut block, ada_keeping_out(the_loom()), &as_ada()),
        Vec::new()
    );
    // and: neither is lifting it twice
    decided(&mut block, BlockCommand::Lift, &as_ada());
    assert_eq!(
        decided(&mut block, BlockCommand::Lift, &as_ada()),
        Vec::new()
    );
}

#[test]
fn a_block_keeps_one_project_out_and_takes_no_other() {
    // given: ada keeping the loom out
    let block = after(ada_keeping_out(the_loom()), &as_ada());

    // when: the same block is asked to keep another project out
    let other = BlockedSubject::Project(ProjectLink::from("project_other"));
    let blocking = block.decide(ada_keeping_out(other), &as_ada());

    // then: it is refused
    assert_eq!(blocking, Err(BlockError::AnotherBlock));
}

#[test]
fn only_whoever_blocked_or_the_system_changes_the_block() {
    // given: ada keeping the loom out
    let block = after(ada_keeping_out(the_loom()), &as_ada());

    // expect: grace may not lift it
    let grace = Agent::Account(AccountId::from("account_grace".to_owned()));
    assert_eq!(
        block.decide(BlockCommand::Lift, &grace),
        Err(BlockError::NotTheirs)
    );
    // and: the system may
    assert_eq!(
        block.decide(BlockCommand::Lift, &Agent::System),
        Ok(vec![BlockEvent::Lifted])
    );
}

#[test]
fn a_block_forgotten_is_over_for_good() {
    // given: ada keeping the loom out, lifted
    let mut block = after(ada_keeping_out(the_loom()), &as_ada());
    decided(&mut block, BlockCommand::Lift, &as_ada());

    // when: it is forgotten, as when her account is deleted
    let forgotten = decided(&mut block, BlockCommand::Forget, &Agent::System);

    // then: it is forgotten, and takes nothing more
    assert_eq!(forgotten, vec![BlockEvent::Forgotten]);
    assert_eq!(block.state(), BlockState::Forgotten);
    for command in [
        ada_keeping_out(the_loom()),
        BlockCommand::Lift,
        BlockCommand::Forget,
    ] {
        assert_eq!(
            block.decide(command, &Agent::System),
            Err(BlockError::Forgotten)
        );
    }
}

#[test]
fn a_snapshot_raises_the_block_as_it_stood() {
    // given: ada keeping the loom out, lifted
    let mut block = after(ada_keeping_out(the_loom()), &as_ada());
    decided(&mut block, BlockCommand::Lift, &as_ada());

    // when: it is snapshotted and raised again from the snapshot
    let snapshot = block.snapshot();
    let raised = Block::from_first(&snapshot, &a_metadata(3)).expect("a snapshot raises a block");

    // then: it stands as it did
    assert!(snapshot.is_snapshot());
    assert_eq!(raised, block);
}
