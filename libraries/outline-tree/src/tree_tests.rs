use crate::{PlacedSection, Tree, Unfit};

type Book = Tree<&'static str, &'static str, &'static str>;

/// A book of three chapters, the first holding three scenes' sections, the second one.
fn a_book() -> Book {
    let mut book = Book::new();
    for (section, under, after) in [
        ("one", None, None),
        ("one.a", Some("one"), None),
        ("one.b", Some("one"), Some("one.a")),
        ("one.c", Some("one"), Some("one.b")),
        ("two", None, Some("one")),
        ("two.a", Some("two"), None),
        ("three", None, Some("two")),
    ] {
        book.add(section, under, after.as_ref(), section)
            .expect("the book should take its sections");
    }

    book
}

/// The book as indented titles, one section to a line.
fn shape(book: &Book) -> Vec<String> {
    book.placed()
        .into_iter()
        .map(|placed| {
            let mut depth = 0;
            let mut walking = placed.parent;
            while let Some(here) = walking {
                depth += 1;
                walking = book.parent_of(&here).copied();
            }

            format!("{}{}", "  ".repeat(depth), placed.title)
        })
        .collect()
}

fn lines(drawn: &[&str]) -> Vec<String> {
    drawn.iter().map(|line| (*line).to_owned()).collect()
}

#[test]
fn a_book_starts_without_sections() {
    // when: a tree is made
    let book = Book::new();

    // then: it holds no sections
    assert!(book.top().is_empty());
    assert!(book.placed().is_empty());
}

#[test]
fn sections_added_stand_where_they_were_asked_for() {
    // when: sections are added after another, after nothing and under another
    let mut book = Book::new();
    book.add("two", None, None, "two").expect("first");
    book.add("three", None, Some(&"two"), "three")
        .expect("after two");
    book.add("one", None, None, "one").expect("before all");
    book.add("one.a", Some("one"), None, "one.a")
        .expect("inside one");

    // then: each stands where it was asked for
    assert_eq!(shape(&book), lines(&["one", "  one.a", "two", "three"]));
}

#[test]
fn a_section_added_twice_or_beside_one_not_there_does_not_fit() {
    // given: a book
    let mut book = a_book();

    // expect: adding a section there already does not fit
    assert_eq!(
        book.add("two", None, None, "again"),
        Err(Unfit::AlreadyThere)
    );
    // and: neither does adding one under a section not there
    assert_eq!(
        book.add("new", Some("nowhere"), None, "new"),
        Err(Unfit::NoSuchSection)
    );
    // and: nor after one not among its siblings
    assert_eq!(
        book.add("new", None, Some(&"one.a"), "new"),
        Err(Unfit::NoSuchNeighbour)
    );
    // and: the book stays as it was
    assert_eq!(book, a_book());
}

#[test]
fn a_section_retitled_keeps_its_place() {
    // given: a book
    let mut book = a_book();

    // when: a section is retitled
    book.retitle(&"one.b", "rain")
        .expect("the section is there");

    // then: it carries the new title where it was
    assert_eq!(book.title_of(&"one.b"), Some(&"rain"));
    assert_eq!(book.rank_of(&"one.b"), Some(1));
}

#[test]
fn a_section_moved_takes_what_is_inside_it_along() {
    // given: a book
    let mut book = a_book();

    // when: the first chapter is moved after the second
    book.move_to(&"one", None, Some(&"two"))
        .expect("the move fits");

    // then: what was inside it moved along
    assert_eq!(
        shape(&book),
        lines(&[
            "two", "  two.a", "one", "  one.a", "  one.b", "  one.c", "three"
        ])
    );
}

#[test]
fn a_section_moved_inside_itself_or_after_itself_does_not_fit() {
    // given: a book
    let mut book = a_book();

    // expect: moving a section under itself or one inside it does not fit
    assert_eq!(
        book.move_to(&"one", Some("one"), None),
        Err(Unfit::WouldContainItself)
    );
    assert_eq!(
        book.move_to(&"one", Some("one.b"), None),
        Err(Unfit::WouldContainItself)
    );
    // and: neither does moving it after itself
    assert_eq!(
        book.move_to(&"two", None, Some(&"two")),
        Err(Unfit::NoSuchNeighbour)
    );
    // and: nor after a section not among its new siblings
    assert_eq!(
        book.move_to(&"two", None, Some(&"one.a")),
        Err(Unfit::NoSuchNeighbour)
    );
    // and: the book stays as it was
    assert_eq!(book, a_book());
}

#[test]
fn a_section_promoted_sits_after_its_parent_and_adopts_the_siblings_after_it() {
    // given: a book
    let mut book = a_book();

    // when: the middle section of the first chapter is promoted
    book.promote(&"one.b").expect("the section is there");

    // then: it follows its old chapter and holds the section that came after it
    assert_eq!(
        shape(&book),
        lines(&[
            "one", "  one.a", "one.b", "  one.c", "two", "  two.a", "three"
        ])
    );
}

#[test]
fn a_section_demoted_goes_last_into_the_one_before_it() {
    // given: a book
    let mut book = a_book();

    // when: the second chapter is demoted
    book.demote(&"two").expect("the section is there");

    // then: it is the last inside the first, with what was inside it
    assert_eq!(
        shape(&book),
        lines(&[
            "one",
            "  one.a",
            "  one.b",
            "  one.c",
            "  two",
            "    two.a",
            "three"
        ])
    );
}

#[test]
fn demoting_and_promoting_again_puts_a_section_back_where_it_was() {
    // given: a book
    let mut book = a_book();

    // when: a section is demoted and promoted again
    book.demote(&"one.b").expect("demoted");
    book.promote(&"one.b").expect("promoted");

    // then: it stands where it was
    assert_eq!(shape(&book), shape(&a_book()));
}

#[test]
fn a_section_with_nowhere_to_step_stays_where_it_is() {
    // given: a book
    let mut book = a_book();

    // when: the first chapter is promoted and demoted
    book.promote(&"one").expect("the section is there");
    book.demote(&"one").expect("the section is there");

    // then: the book stays as it was
    assert_eq!(book, a_book());
}

#[test]
fn a_section_removed_leaves_what_was_inside_it_in_its_place() {
    // given: a book
    let mut book = a_book();

    // when: the first chapter is removed
    book.remove(&"one").expect("the section is there");

    // then: what was inside it takes its place at the top
    assert_eq!(
        shape(&book),
        lines(&["one.a", "one.b", "one.c", "two", "  two.a", "three"])
    );
    assert_eq!(book.parent_of(&"one.a"), None);
}

#[test]
fn a_section_removed_from_among_its_siblings_leaves_its_own_in_its_place_there() {
    // given: a book whose middle section of the first chapter holds two of its own
    let mut book = a_book();
    book.add("one.b.1", Some("one.b"), None, "one.b.1")
        .expect("inside");
    book.add("one.b.2", Some("one.b"), Some(&"one.b.1"), "one.b.2")
        .expect("inside");

    // when: that section is removed
    book.remove(&"one.b").expect("the section is there");

    // then: its own take its place between its siblings
    assert_eq!(
        shape(&book),
        lines(&[
            "one",
            "  one.a",
            "  one.b.1",
            "  one.b.2",
            "  one.c",
            "two",
            "  two.a",
            "three"
        ])
    );
}

#[test]
fn a_change_to_a_section_not_there_does_not_fit() {
    // given: a book
    let mut book = a_book();

    // expect: no change fits a section that is not there
    assert_eq!(book.retitle(&"nowhere", "title"), Err(Unfit::NoSuchSection));
    assert_eq!(
        book.move_to(&"nowhere", None, None),
        Err(Unfit::NoSuchSection)
    );
    assert_eq!(book.promote(&"nowhere"), Err(Unfit::NoSuchSection));
    assert_eq!(book.demote(&"nowhere"), Err(Unfit::NoSuchSection));
    assert_eq!(book.remove(&"nowhere"), Err(Unfit::NoSuchSection));
    assert_eq!(
        book.attach("rain", &"nowhere", None),
        Err(Unfit::NoSuchSection)
    );
    // and: the book stays as it was
    assert_eq!(book, a_book());
}

#[test]
fn something_attached_leaves_where_it_was_and_lands_after_its_neighbour() {
    // given: a book with two scenes in one section and one in another
    let mut book = a_book();
    book.attach("arrival", &"one.a", None).expect("attached");
    book.attach("rain", &"one.a", Some(&"arrival"))
        .expect("attached");
    book.attach("storm", &"two.a", None).expect("attached");

    // when: the first scene is attached after the one in the other section
    book.attach("arrival", &"two.a", Some(&"storm"))
        .expect("attached");

    // then: it has left the first section
    assert_eq!(book.attachments_in(&"one.a"), ["rain"]);
    // and: lies after its neighbour in the other
    assert_eq!(book.attachments_in(&"two.a"), ["storm", "arrival"]);
    assert_eq!(book.section_holding(&"arrival"), Some(&"two.a"));
}

#[test]
fn something_attached_after_itself_or_after_what_is_not_there_does_not_fit() {
    // given: a book with a scene in a section
    let mut book = a_book();
    book.attach("arrival", &"one.a", None).expect("attached");

    // expect: attaching it after itself does not fit
    assert_eq!(
        book.attach("arrival", &"one.a", Some(&"arrival")),
        Err(Unfit::NoSuchNeighbour)
    );
    // and: neither does attaching after something not in that section
    assert_eq!(
        book.attach("rain", &"two.a", Some(&"arrival")),
        Err(Unfit::NoSuchNeighbour)
    );
}

#[test]
fn something_detached_leaves_and_what_is_not_attached_does_not_fit() {
    // given: a book with a scene attached
    let mut book = a_book();
    book.attach("arrival", &"one.a", None).expect("attached");

    // when: it is detached
    book.detach(&"arrival").expect("it is attached");

    // then: it has left
    assert!(book.attachments_in(&"one.a").is_empty());
    // and: detaching it again does not fit
    assert_eq!(book.detach(&"arrival"), Err(Unfit::NotAttached));
}

#[test]
fn a_tree_made_of_its_placed_sections_is_the_same_tree() {
    // given: a book with a scene attached
    let mut book = a_book();
    book.attach("arrival", &"one.a", None).expect("attached");

    // when: a tree is made of its sections as placed
    let again = Book::of(book.placed());

    // then: it is the same book
    assert_eq!(again, book);
}

#[test]
fn a_section_placed_under_one_not_there_is_left_out_of_the_reading_order() {
    // when: a tree is made of a section and one under a section not given
    let book = Book::of([
        PlacedSection {
            section: "one",
            parent: None,
            title: "one",
            attachments: Vec::new(),
        },
        PlacedSection {
            section: "lost",
            parent: Some("nowhere"),
            title: "lost",
            attachments: Vec::new(),
        },
    ]);

    // then: only the first is read
    assert_eq!(shape(&book), lines(&["one"]));
}

#[test]
fn a_book_is_read_with_each_section_before_what_lies_inside_it_and_as_deep_as_it_is_nested() {
    // given: a book
    let book = a_book();

    // expect: it reads each section before those inside it, each with how deep it is nested
    assert_eq!(
        book.reading_order(),
        vec![
            (0, &"one"),
            (1, &"one.a"),
            (1, &"one.b"),
            (1, &"one.c"),
            (0, &"two"),
            (1, &"two.a"),
            (0, &"three"),
        ]
    );
    // and: a section's depth is the same alone
    assert_eq!(book.depth_of(&"one.b"), Some(1));
    assert_eq!(book.depth_of(&"three"), Some(0));
    assert_eq!(book.depth_of(&"four"), None);
}

#[test]
fn what_lies_within_a_section_is_itself_and_everything_inside_it_in_reading_order() {
    // given: a book with a section nested two deep
    let mut book = a_book();
    book.add("one.b.i", Some("one.b"), None, "one.b.i")
        .expect("inside one.b");

    // expect: within a section lie itself and everything inside it, however deep
    assert_eq!(
        book.within(&"one"),
        vec![&"one", &"one.a", &"one.b", &"one.b.i", &"one.c"]
    );
    // and: within a section with nothing inside lies itself alone
    assert_eq!(book.within(&"three"), vec![&"three"]);
    // and: within a section not there lies nothing
    assert!(book.within(&"four").is_empty());
}

#[test]
fn the_siblings_of_a_section_are_those_under_the_same_parent_itself_among_them() {
    // given: a book
    let book = a_book();

    // expect: a section's siblings are those beside it in their order, itself among them
    assert_eq!(book.siblings_of(&"one.b"), ["one.a", "one.b", "one.c"]);
    assert_eq!(book.siblings_of(&"two"), ["one", "two", "three"]);
    // and: those under a section, or at the top, are the same
    assert_eq!(book.under(Some(&"two")), ["two.a"]);
    assert_eq!(book.under(None), ["one", "two", "three"]);
    // and: a section not there has none
    assert!(book.siblings_of(&"four").is_empty());
}

#[test]
fn a_section_is_placed_alone_as_the_whole_tree_places_it() {
    // given: a book with something attached
    let mut book = a_book();
    book.attach("a scene", &"one.b", None)
        .expect("one.b is there");

    // expect: a section placed alone is the same as among all the sections placed
    assert_eq!(
        book.placement_of(&"one.b"),
        book.placed()
            .into_iter()
            .find(|placed| placed.section == "one.b")
    );
    // and: a section not there has no placement
    assert_eq!(book.placement_of(&"four"), None);
}
