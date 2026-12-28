use context::PROJECT;
use eventsourcing::{Aggregate, AggregateContext, AggregateId, Event, EventMetadata, Version};

use crate::board::{
    Board, BoardCommand, BoardError, BoardEvent, IdeaLink, KIND, PositionedIdea, ProjectLink,
};
use crate::size::Size;
use crate::spot::Spot;

fn a_metadata(version: u64) -> EventMetadata {
    EventMetadata {
        aggregate: AggregateId::from("board_1"),
        kind: KIND,
        version: Version::of(version),
        agent: eventsourcing::an_author(),
        occurred_at: clock::at(1_000),
        is_snapshot: false,
        context: AggregateContext::default(),
    }
}

fn an_idea(named: &str) -> IdeaLink {
    IdeaLink::from(named)
}

fn a_started_board() -> Board {
    let started = BoardEvent::Started {
        project: ProjectLink::from("project_1"),
    };

    Board::from_first(&started, &a_metadata(1)).expect("a start should raise a board")
}

fn pinned_order(board: &Board) -> Vec<IdeaLink> {
    board.ideas().into_iter().map(|held| held.idea).collect()
}

fn a_board_holding(idea: &IdeaLink, at_spot: Spot) -> Board {
    let mut board = a_started_board();
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: idea.clone(),
            at: at_spot,
            size: Size::CARD,
        },
        &a_metadata(2),
    );

    board
}

#[test]
fn a_board_begins_by_being_started_for_a_project() {
    // when: a board is started for a project
    let events = Board::begin(
        BoardCommand::Start {
            project: ProjectLink::from("project_1"),
        },
        &eventsourcing::an_author(),
    )
    .expect("starting should succeed");

    // then: it is started for that project
    assert_eq!(
        events,
        vec![BoardEvent::Started {
            project: ProjectLink::from("project_1"),
        }]
    );
}

#[test]
fn nothing_can_be_pinned_before_the_board_exists() {
    // when: an idea is pinned to a board that does not exist
    let refused = Board::begin(
        BoardCommand::Pin {
            idea: an_idea("idea_1"),
            at: Spot::ORIGIN,
            size: Size::CARD,
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as not started yet
    assert_eq!(refused, Err(BoardError::NotStartedYet));
}

#[test]
fn a_board_cannot_be_started_twice() {
    // given: a started board
    let board = a_started_board();

    // when: it is started again
    let refused = board.decide(
        BoardCommand::Start {
            project: ProjectLink::from("project_2"),
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as already started
    assert_eq!(refused, Err(BoardError::AlreadyStarted));
}

#[test]
fn a_started_board_holds_nothing_yet() {
    // expect: a started board holds no ideas
    assert!(a_started_board().ideas().is_empty());
}

#[test]
fn pinning_an_idea_puts_it_where_it_was_dropped() {
    // given: a started board
    let board = a_started_board();
    // and: an idea
    let idea = an_idea("idea_1");

    // when: the idea is pinned at a spot
    let events = board
        .decide(
            BoardCommand::Pin {
                idea: idea.clone(),
                at: Spot::at(120, -40),
                size: Size::CARD,
            },
            &eventsourcing::an_author(),
        )
        .expect("pinning should succeed");

    // then: it is pinned at that spot
    assert_eq!(
        events,
        vec![BoardEvent::IdeaPinned {
            idea,
            at: Spot::at(120, -40),
            size: Size::CARD,
        }]
    );
}

#[test]
fn a_pinned_idea_can_be_found_at_its_spot() {
    // given: an idea
    let idea = an_idea("idea_1");

    // when: a board holds it at a spot
    let board = a_board_holding(&idea, Spot::at(120, -40));

    // then: the idea is found at that spot
    assert_eq!(board.spot_of(&idea), Some(Spot::at(120, -40)));
    assert_eq!(
        board.ideas(),
        [PositionedIdea {
            idea,
            spot: Spot::at(120, -40),
            size: Size::CARD,
        }]
    );
}

#[test]
fn the_same_idea_cannot_be_pinned_twice() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let board = a_board_holding(&idea, Spot::ORIGIN);

    // when: the same idea is pinned again
    let refused = board.decide(
        BoardCommand::Pin {
            idea,
            at: Spot::at(9, 9),
            size: Size::CARD,
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as already pinned
    assert_eq!(
        refused,
        Err(BoardError::AlreadyPinned),
        "a second pin is a move, and the caller should say so"
    );
}

#[test]
fn moving_an_idea_takes_it_to_the_new_spot() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let mut board = a_board_holding(&idea, Spot::at(10, 10));

    // when: the idea is moved to a new spot
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: idea.clone(),
                to: Some(Spot::at(300, 20)),
                size: None,
            },
            &eventsourcing::an_author(),
        )
        .expect("moving should succeed");
    board.apply(&events[0], &a_metadata(3));

    // then: it is at the new spot
    assert_eq!(board.spot_of(&idea), Some(Spot::at(300, 20)));
}

#[test]
fn moving_an_idea_nowhere_is_not_a_move() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let board = a_board_holding(&idea, Spot::at(10, 10));

    // when: the idea is moved to where it already is
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea,
                to: Some(Spot::at(10, 10)),
                size: None,
            },
            &eventsourcing::an_author(),
        )
        .expect("moving should succeed");

    // then: nothing happens
    assert!(
        events.is_empty(),
        "a drag that ends where it began must not fill the log"
    );
}

#[test]
fn an_idea_that_is_not_on_the_board_cannot_be_moved() {
    // given: a board without the idea
    let board = a_started_board();

    // when: the idea is moved
    let refused = board.decide(
        BoardCommand::Reshape {
            idea: an_idea("idea_1"),
            to: Some(Spot::ORIGIN),
            size: None,
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as not pinned
    assert_eq!(refused, Err(BoardError::NotPinned));
}

#[test]
fn unpinning_takes_an_idea_off_the_board() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let mut board = a_board_holding(&idea, Spot::at(10, 10));

    // when: the idea is unpinned
    let events = board
        .decide(
            BoardCommand::Unpin { idea: idea.clone() },
            &eventsourcing::an_author(),
        )
        .expect("unpinning should succeed");
    board.apply(&events[0], &a_metadata(3));

    // then: it is off the board
    assert_eq!(board.spot_of(&idea), None);
    assert!(board.ideas().is_empty());
}

#[test]
fn an_idea_that_is_not_on_the_board_cannot_be_unpinned() {
    // given: a board without the idea
    let board = a_started_board();

    // when: the idea is unpinned
    let refused = board.decide(
        BoardCommand::Unpin {
            idea: an_idea("idea_1"),
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as not pinned
    assert_eq!(refused, Err(BoardError::NotPinned));
}

#[test]
fn unpinning_one_idea_leaves_the_others_where_they_are() {
    // given: a board holding two ideas
    let staying = an_idea("idea_1");
    let going = an_idea("idea_2");
    let mut board = a_board_holding(&staying, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: going.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );

    // when: one of them is unpinned
    board.apply(&BoardEvent::IdeaUnpinned { idea: going }, &a_metadata(4));

    // then: the other stays where it was
    assert_eq!(board.spot_of(&staying), Some(Spot::at(10, 10)));
}

#[test]
fn ideas_keep_the_order_they_were_pinned_in() {
    // given: two ideas pinned one after the other
    let first = an_idea("idea_1");
    let second = an_idea("idea_2");
    let mut board = a_board_holding(&first, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: second.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );

    // expect: the board holds them in the order they were pinned
    assert_eq!(
        board
            .ideas()
            .into_iter()
            .map(|held| held.idea)
            .collect::<Vec<_>>(),
        vec![first, second],
        "the order ideas come back in is the order they stack on the board"
    );
}

#[test]
fn moving_an_idea_does_not_restack_the_board() {
    // given: two ideas pinned one after the other
    let first = an_idea("idea_1");
    let second = an_idea("idea_2");
    let mut board = a_board_holding(&first, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: second.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );

    // when: the first one is moved
    board.apply(
        &BoardEvent::IdeaMoved {
            idea: first.clone(),
            to: Spot::at(99, 99),
        },
        &a_metadata(4),
    );

    // then: they keep their order
    assert_eq!(
        board
            .ideas()
            .into_iter()
            .map(|held| held.idea)
            .collect::<Vec<_>>(),
        vec![first, second],
        "a drag must not send a card to the front or the back"
    );
}

#[test]
fn unpinning_an_idea_leaves_the_rest_in_order() {
    // given: four ideas pinned one after the other
    let first = an_idea("idea_1");
    let going = an_idea("idea_2");
    let third = an_idea("idea_3");
    let last = an_idea("idea_4");
    let mut board = a_board_holding(&first, Spot::at(10, 10));
    for (idea, version) in [(&going, 3), (&third, 4), (&last, 5)] {
        board.apply(
            &BoardEvent::IdeaPinned {
                idea: idea.clone(),
                at: Spot::at(20, 20),
                size: Size::CARD,
            },
            &a_metadata(version),
        );
    }

    // when: the second one is unpinned
    board.apply(&BoardEvent::IdeaUnpinned { idea: going }, &a_metadata(6));

    // then: the rest keep their order
    assert_eq!(
        pinned_order(&board),
        vec![first, third, last],
        "taking a card off the board must not shuffle the ones left, so the gap closes rather than \
         being filled from the end"
    );
}

#[test]
fn the_board_does_not_ask_whether_the_idea_exists() {
    // given: a started board
    let board = a_started_board();

    // when: an idea that may no longer exist is pinned
    let pinned = board.decide(
        BoardCommand::Pin {
            idea: an_idea("idea_that_was_discarded"),
            at: Spot::ORIGIN,
            size: Size::CARD,
        },
        &eventsourcing::an_author(),
    );

    // then: it is pinned
    assert!(
        pinned.is_ok(),
        "a board may not reach into ideas, so a dangling positioned is the client's to tolerate"
    );
}

#[test]
fn a_board_survives_on_its_snapshot_alone() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let board = a_board_holding(&idea, Spot::at(7, 8));

    // when: it is raised again from its snapshot alone
    let snapshot = board.snapshot();
    let recovered =
        Board::from_first(&snapshot, &a_metadata(9)).expect("a snapshot should restore");

    // then: it is the same board
    assert_eq!(recovered, board);
}

#[test]
fn a_snapshot_says_it_is_one() {
    // expect: a snapshot says it is one
    assert!(a_started_board().snapshot().is_snapshot());
}

#[test]
fn a_pinned_idea_keeps_the_size_it_was_given() {
    // given: a started board
    let board = a_started_board();
    // and: an idea
    let idea = an_idea("idea_1");

    // when: the idea is pinned with a size
    let events = board
        .decide(
            BoardCommand::Pin {
                idea: idea.clone(),
                at: Spot::at(120, -40),
                size: Size::of(400, 90),
            },
            &eventsourcing::an_author(),
        )
        .expect("pinning should succeed");

    // then: it is pinned with that size
    assert_eq!(
        events,
        vec![BoardEvent::IdeaPinned {
            idea,
            at: Spot::at(120, -40),
            size: Size::of(400, 90),
        }]
    );
}

#[test]
fn a_card_without_extent_cannot_be_pinned() {
    // given: a started board
    let board = a_started_board();

    // when: an idea is pinned without extent
    for shapeless in [Size::of(0, 84), Size::of(168, 0), Size::of(-1, -1)] {
        // then: it is refused as shapeless
        assert_eq!(
            board.decide(
                BoardCommand::Pin {
                    idea: an_idea("idea_1"),
                    at: Spot::ORIGIN,
                    size: shapeless,
                },
                &eventsourcing::an_author(),
            ),
            Err(BoardError::Shapeless),
            "{shapeless} should not be a card"
        );
    }
}

#[test]
fn resizing_an_idea_gives_it_the_new_extent() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let mut board = a_board_holding(&idea, Spot::at(10, 10));

    // when: the idea is resized
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: idea.clone(),
                to: None,
                size: Some(Size::of(400, 90)),
            },
            &eventsourcing::an_author(),
        )
        .expect("resizing should succeed");
    board.apply(&events[0], &a_metadata(3));

    // then: it has the new size
    assert_eq!(
        events,
        vec![BoardEvent::IdeaResized {
            idea: idea.clone(),
            to: Size::of(400, 90),
        }]
    );
    assert_eq!(board.size_of(&idea), Some(Size::of(400, 90)));
    // and: it stays at its spot
    assert_eq!(
        board.spot_of(&idea),
        Some(Spot::at(10, 10)),
        "resizing from a corner that does not move must leave the spot alone"
    );
}

#[test]
fn dragging_an_edge_both_moves_and_resizes_in_one_go() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let mut board = a_board_holding(&idea, Spot::at(100, 100));

    // when: the idea is moved and resized in one reshape
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: idea.clone(),
                to: Some(Spot::at(60, 100)),
                size: Some(Size::of(208, 84)),
            },
            &eventsourcing::an_author(),
        )
        .expect("reshaping should succeed");
    for (nth, event) in events.iter().enumerate() {
        board.apply(event, &a_metadata(3 + nth as u64));
    }

    // then: it is both moved and resized
    assert_eq!(
        events,
        vec![
            BoardEvent::IdeaMoved {
                idea: idea.clone(),
                to: Spot::at(60, 100),
            },
            BoardEvent::IdeaResized {
                idea: idea.clone(),
                to: Size::of(208, 84),
            },
        ],
        "one gesture, two facts, and the log should say both"
    );
    assert_eq!(board.spot_of(&idea), Some(Spot::at(60, 100)));
    assert_eq!(board.size_of(&idea), Some(Size::of(208, 84)));
}

#[test]
fn reshaping_an_idea_into_the_shape_it_already_has_is_not_a_change() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let board = a_board_holding(&idea, Spot::at(10, 10));

    // when: it is reshaped into the spot and size it already has
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea,
                to: Some(Spot::at(10, 10)),
                size: Some(Size::CARD),
            },
            &eventsourcing::an_author(),
        )
        .expect("reshaping should succeed");

    // then: nothing happens
    assert!(
        events.is_empty(),
        "a gesture that changes nothing must not fill the log"
    );
}

#[test]
fn a_card_stays_within_reach_of_the_middle_and_at_most_so_large() {
    // given: a started board, and one holding an idea
    let board = a_started_board();
    let idea = an_idea("idea_1");
    let holding = a_board_holding(&idea, Spot::at(10, 10));

    // when: an idea is pinned too far off or too large, or moved or resized so
    let refused = [
        board.decide(
            BoardCommand::Pin {
                idea: an_idea("idea_2"),
                at: Spot::at(1_000_001, 0),
                size: Size::CARD,
            },
            &eventsourcing::an_author(),
        ),
        board.decide(
            BoardCommand::Pin {
                idea: an_idea("idea_2"),
                at: Spot::ORIGIN,
                size: Size::of(168, 100_001),
            },
            &eventsourcing::an_author(),
        ),
        holding.decide(
            BoardCommand::Reshape {
                idea: idea.clone(),
                to: Some(Spot::at(0, -1_000_001)),
                size: None,
            },
            &eventsourcing::an_author(),
        ),
        holding.decide(
            BoardCommand::Reshape {
                idea: idea.clone(),
                to: None,
                size: Some(Size::of(100_001, 84)),
            },
            &eventsourcing::an_author(),
        ),
    ];

    // then: each is refused as out of reach
    for refusal in refused {
        assert_eq!(refusal, Err(BoardError::OutOfReach));
    }
    // and: the farthest spot and the largest size are kept
    assert!(
        board
            .decide(
                BoardCommand::Pin {
                    idea: an_idea("idea_2"),
                    at: Spot::at(-1_000_000, 1_000_000),
                    size: Size::of(100_000, 100_000),
                },
                &eventsourcing::an_author(),
            )
            .is_ok()
    );
}

#[test]
fn a_card_cannot_be_resized_into_nothing() {
    // given: a board holding an idea
    let idea = an_idea("idea_1");
    let board = a_board_holding(&idea, Spot::at(10, 10));

    // when: it is resized to no height
    let refused = board.decide(
        BoardCommand::Reshape {
            idea,
            to: None,
            size: Some(Size::of(168, 0)),
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as shapeless
    assert_eq!(refused, Err(BoardError::Shapeless));
}

#[test]
fn an_idea_that_is_not_on_the_board_cannot_be_reshaped() {
    // given: a board without the idea
    let board = a_started_board();

    // when: the idea is resized
    let refused = board.decide(
        BoardCommand::Reshape {
            idea: an_idea("idea_1"),
            to: None,
            size: Some(Size::of(400, 90)),
        },
        &eventsourcing::an_author(),
    );

    // then: it is refused as not pinned
    assert_eq!(refused, Err(BoardError::NotPinned));
}

#[test]
fn a_snapshot_remembers_how_big_each_card_was() {
    // given: a board holding a resized idea
    let idea = an_idea("idea_1");
    let mut board = a_board_holding(&idea, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaResized {
            idea: idea.clone(),
            to: Size::of(400, 90),
        },
        &a_metadata(3),
    );

    // when: it is raised again from its snapshot
    let taken = board.snapshot();
    let regrown =
        Board::from_first(&taken, &a_metadata(4)).expect("a snapshot should raise a board");

    // then: the idea keeps its size and spot
    assert_eq!(regrown.size_of(&idea), Some(Size::of(400, 90)));
    assert_eq!(regrown.spot_of(&idea), Some(Spot::at(10, 10)));
}

#[test]
fn moving_an_idea_brings_it_to_the_front() {
    // given: a board holding two ideas, one over the other
    let under = an_idea("idea_1");
    let over = an_idea("idea_2");
    let mut board = a_board_holding(&under, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: over.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );
    assert_eq!(pinned_order(&board), vec![under.clone(), over.clone()]);

    // when: the one underneath is moved
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: under.clone(),
                to: Some(Spot::at(30, 30)),
                size: None,
            },
            &eventsourcing::an_author(),
        )
        .expect("moving should succeed");
    for (nth, event) in events.iter().enumerate() {
        board.apply(event, &a_metadata(4 + nth as u64));
    }

    // then: it is moved and raised
    assert_eq!(
        events,
        vec![
            BoardEvent::IdeaMoved {
                idea: under.clone(),
                to: Spot::at(30, 30),
            },
            BoardEvent::IdeaRaised {
                idea: under.clone(),
            },
        ]
    );
    // and: it is now on top
    assert_eq!(
        pinned_order(&board),
        vec![over, under],
        "the card you just touched should not hide behind one pinned later"
    );
}

#[test]
fn moving_the_card_that_is_already_in_front_does_not_raise_it_again() {
    // given: a board holding two ideas, one over the other
    let under = an_idea("idea_1");
    let over = an_idea("idea_2");
    let mut board = a_board_holding(&under, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: over.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );

    // when: the one on top is moved
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: over,
                to: Some(Spot::at(40, 40)),
                size: None,
            },
            &eventsourcing::an_author(),
        )
        .expect("moving should succeed");

    // then: it is only moved
    assert_eq!(
        events.len(),
        1,
        "raising what is already on top says nothing"
    );
    assert!(matches!(events[0], BoardEvent::IdeaMoved { .. }));
}

#[test]
fn resizing_an_idea_leaves_the_stack_alone() {
    // given: a board holding two ideas, one over the other
    let under = an_idea("idea_1");
    let over = an_idea("idea_2");
    let mut board = a_board_holding(&under, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: over.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );

    // when: the one underneath is resized
    let events = board
        .decide(
            BoardCommand::Reshape {
                idea: under.clone(),
                to: None,
                size: Some(Size::of(400, 90)),
            },
            &eventsourcing::an_author(),
        )
        .expect("resizing should succeed");
    for (nth, event) in events.iter().enumerate() {
        board.apply(event, &a_metadata(4 + nth as u64));
    }

    // then: they keep their order
    assert_eq!(
        pinned_order(&board),
        vec![under, over],
        "stretching a card is not the same as reaching for it"
    );
}

#[test]
fn a_snapshot_remembers_the_order_the_cards_are_stacked_in() {
    // given: a board whose bottom idea was raised
    let under = an_idea("idea_1");
    let over = an_idea("idea_2");
    let mut board = a_board_holding(&under, Spot::at(10, 10));
    board.apply(
        &BoardEvent::IdeaPinned {
            idea: over.clone(),
            at: Spot::at(20, 20),
            size: Size::CARD,
        },
        &a_metadata(3),
    );
    board.apply(
        &BoardEvent::IdeaRaised {
            idea: under.clone(),
        },
        &a_metadata(4),
    );

    // when: it is raised again from its snapshot
    let regrown = Board::from_first(&board.snapshot(), &a_metadata(5))
        .expect("a snapshot should raise a board");

    // then: its ideas keep their order
    assert_eq!(pinned_order(&regrown), vec![over, under]);
}

#[test]
fn a_board_can_be_discarded() {
    // given: a started board
    let board = a_started_board();

    // when: it is discarded
    let events = board
        .decide(BoardCommand::Discard, &eventsourcing::an_author())
        .expect("discarding should succeed");

    // then: it is discarded
    assert_eq!(events, vec![BoardEvent::Discarded]);
}

#[test]
fn a_discarded_board_refuses_everything() {
    // given: a discarded board
    let mut board = a_board_holding(&an_idea("idea_1"), Spot::ORIGIN);
    board.apply(&BoardEvent::Discarded, &a_metadata(9));

    // when: anything is asked of it
    for command in [
        BoardCommand::Start {
            project: ProjectLink::from("project_1"),
        },
        BoardCommand::Pin {
            idea: an_idea("idea_2"),
            at: Spot::ORIGIN,
            size: Size::CARD,
        },
        BoardCommand::Reshape {
            idea: an_idea("idea_1"),
            to: Some(Spot::at(10, 10)),
            size: None,
        },
        BoardCommand::Unpin {
            idea: an_idea("idea_1"),
        },
        BoardCommand::Discard,
    ] {
        // then: it is refused as discarded
        assert_eq!(
            board.decide(command, &eventsourcing::an_author()),
            Err(BoardError::Discarded),
            "a board is discarded when its project is deleted, so anything still holding a \
             reference to it must be refused rather than quietly allowed"
        );
    }
}

#[test]
fn a_discarded_board_still_says_what_it_held() {
    // given: a discarded board that held an idea
    let mut board = a_board_holding(&an_idea("idea_1"), Spot::ORIGIN);
    board.apply(&BoardEvent::Discarded, &a_metadata(9));

    // then: it says it is discarded
    assert!(board.is_discarded());
    // and: it has ended, for its events to be forgotten in time
    assert!(board.has_ended());
    // and: it still holds the idea
    assert_eq!(
        pinned_order(&board),
        vec![an_idea("idea_1")],
        "the stream is the audit log, so a discarded board still reads back what was on it"
    );
}

#[test]
fn a_snapshot_remembers_that_the_board_was_discarded() {
    // given: a discarded board
    let mut board = a_board_holding(&an_idea("idea_1"), Spot::ORIGIN);
    board.apply(&BoardEvent::Discarded, &a_metadata(9));

    // when: its snapshot is taken
    let snapshot = board.snapshot();

    // then: raising it again gives the discarded board
    assert_eq!(
        Board::from_first(&snapshot, &a_metadata(10)).expect("a snapshot should raise a board"),
        board,
        "compaction must not resurrect a discarded board by forgetting it ever ended"
    );
}

#[test]
fn a_board_is_in_the_context_of_its_project() {
    // expect: a board is in the context of its project
    assert_eq!(a_started_board().context().get(PROJECT), Some("project_1"));
}
