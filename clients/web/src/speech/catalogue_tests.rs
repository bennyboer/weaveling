use std::collections::BTreeSet;
use std::iter;

use fluent_bundle::FluentArgs;
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser;

use crate::speech::catalogue;
use crate::speech::catalogue::{CATALOGUES, ENGLISH};
use crate::speech::language::Language;

fn source_of(language: Language) -> &'static str {
    match language {
        Language::English => ENGLISH,
        Language::German => include_str!("../../public/catalogue/de.ftl"),
        Language::Spanish => include_str!("../../public/catalogue/es.ftl"),
        Language::French => include_str!("../../public/catalogue/fr.ftl"),
        Language::Portuguese => include_str!("../../public/catalogue/pt-BR.ftl"),
    }
}

fn fetched(language: Language) {
    catalogue::taken_in(language, source_of(language).to_owned());
}

fn messages_of(language: Language) -> Vec<(String, BTreeSet<String>)> {
    let parsed = parser::parse(source_of(language))
        .unwrap_or_else(|(_, errors)| panic!("{language:?} does not parse: {errors:?}"));

    parsed
        .body
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Message(message) => Some(message),
            _ => None,
        })
        .map(|message| {
            let mut asked_for = BTreeSet::new();
            if let Some(pattern) = &message.value {
                gather(pattern, &mut asked_for);
            }

            (message.id.name.to_owned(), asked_for)
        })
        .collect()
}

fn gather(pattern: &Pattern<&str>, asked_for: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        match element {
            PatternElement::Placeable {
                expression: Expression::Inline(inline),
            } => asked(inline, asked_for),
            PatternElement::Placeable {
                expression: Expression::Select { selector, variants },
            } => {
                asked(selector, asked_for);
                for variant in variants {
                    gather(&variant.value, asked_for);
                }
            }
            PatternElement::TextElement { .. } => {}
        }
    }
}

fn asked(inline: &InlineExpression<&str>, asked_for: &mut BTreeSet<String>) {
    if let InlineExpression::VariableReference { id } = inline {
        asked_for.insert(id.name.to_owned());
    }
}

#[test]
fn the_names_a_message_asks_for_are_found_in_its_choices_too() {
    // given: a message asking for one name in its selector and others in its choices
    let parsed = parser::parse(
        "chosen = { $count ->
[one] { $name }
   *[other] { $place }
}
",
    )
    .unwrap_or_else(|(_, errors)| panic!("{errors:?}"));
    let Some(Entry::Message(message)) = parsed.body.first() else {
        panic!("no message");
    };
    let mut asked_for = BTreeSet::new();

    // when: the names it asks for are gathered
    gather(message.value.as_ref().unwrap(), &mut asked_for);

    // then: all of them are found
    assert_eq!(
        asked_for,
        BTreeSet::from(["count".to_owned(), "name".to_owned(), "place".to_owned()])
    );
}

#[test]
fn no_language_words_a_message_twice() {
    // expect: each message once in every language's catalogue
    for language in Language::EVERY {
        let mut seen = BTreeSet::new();

        for (message, _) in messages_of(language) {
            assert!(
                seen.insert(message.clone()),
                "{language:?} words {message} twice"
            );
        }
    }
}

#[test]
fn every_language_words_every_message_english_does_asking_for_the_same() {
    // given: the messages english words and the names each asks for
    let english: BTreeSet<_> = messages_of(Language::English).into_iter().collect();

    // when: each language's messages are read
    for language in Language::EVERY {
        let worded: BTreeSet<_> = messages_of(language).into_iter().collect();

        // then: they are the same messages asking for the same names
        assert_eq!(worded, english, "{language:?} differs from English");
    }
}

#[test]
fn a_message_is_worded_in_the_language_asked_for() {
    // given: german's catalogue fetched
    fetched(Language::German);

    // expect: one message worded in german and in english
    assert_eq!(
        catalogue::worded(Language::German, "workspace-heading", None),
        "Deine Projekte"
    );
    assert_eq!(
        catalogue::worded(Language::English, "workspace-heading", None),
        "Your projects"
    );
}

#[test]
fn a_name_is_set_into_its_message_without_marks_around_it() {
    // given: a name, and german's catalogue fetched
    let mut args = FluentArgs::new();
    args.set("name", "The loom");
    fetched(Language::German);

    // then: the message asking for it carries it with no marks set around it
    assert_eq!(
        catalogue::worded(Language::German, "trash-project-fate", Some(&args)),
        "„The loom“ lässt sich 30 Tage lang aus dem Papierkorb wiederherstellen. Danach ist es für immer weg."
    );
}

#[test]
fn a_language_not_fetched_yet_is_spoken_in_english() {
    // when: a message is worded in german before its catalogue is fetched
    let worded = catalogue::worded(Language::German, "workspace-heading", None);

    // then: it is worded in english, the one catalogue built in and read
    assert_eq!(worded, "Your projects");
    CATALOGUES.with(|catalogues| {
        for language in Language::EVERY {
            assert_eq!(
                catalogues[language as usize].get().is_some(),
                language == Language::English,
                "{language:?}"
            );
        }
    });
}

#[test]
fn a_count_takes_the_form_its_language_gives_it() {
    // given: a message about a count in german
    fetched(Language::German);
    let rewriting = |done: u32, total: u32| {
        let mut args = FluentArgs::new();
        args.set("done", done);
        args.set("total", total);

        catalogue::worded(Language::German, "restyling-running", Some(&args))
    };

    // then: one takes the singular and more the plural
    assert_eq!(
        rewriting(0, 1),
        "Die Anführungszeichen werden neu gesetzt: 0 von 1 Szene."
    );
    assert_eq!(
        rewriting(1, 3),
        "Die Anführungszeichen werden neu gesetzt: 1 von 3 Szenen."
    );
}

#[test]
fn the_trash_is_named_with_how_many_projects_it_holds() {
    // given: the trash's name for a count, and german's catalogue fetched
    fetched(Language::German);
    let named = |language: Language, count: u32| {
        let mut args = FluentArgs::new();
        args.set("count", count);

        catalogue::worded(language, "workspace-trash-link", Some(&args))
    };

    // then: it tells how many projects, in each language's form
    assert_eq!(named(Language::English, 1), "Trash, 1 project");
    assert_eq!(named(Language::English, 4), "Trash, 4 projects");
    assert_eq!(named(Language::German, 4), "Papierkorb, 4 Projekte");
}

#[test]
fn every_refusal_the_server_names_is_worded() {
    // given: every refusal any feature names
    let every = projects_contract::refused::EVERY
        .into_iter()
        .chain(accounts_contract::refused::EVERY)
        .chain(invitations_contract::refused::EVERY)
        .chain(members_contract::refused::EVERY)
        .chain(boards_contract::refused::EVERY)
        .chain(ideas_contract::refused::EVERY)
        .chain(outline_contract::refused::EVERY)
        .chain(scenes_contract::refused::EVERY)
        .chain(refusals_contract::refused::EVERY)
        .chain(rebuilds_contract::refused::EVERY)
        .chain(assets_contract::refused::EVERY)
        .chain(blocks_contract::refused::EVERY)
        .chain(readings_contract::refused::EVERY)
        .chain(feedback_contract::refused::EVERY)
        .chain(guests_contract::refused::EVERY)
        .chain(notifications_contract::refused::EVERY);

    // then: english words each of them
    for kind in every {
        assert!(
            catalogue::knows(Language::English, &format!("refused-{kind}")),
            "{kind} is not worded"
        );
    }
}

/// The lists each feature rebuilds, by the feature that keeps them, as the server names them.
/// The client cannot ask for them, so a list or feature added to a rebuild chore is added here too.
const REBUILT_LISTS: [(&str, &[&str]); 14] = [
    ("projects", &["project-catalog", "project-restatement"]),
    ("scenes", &["scene-catalog"]),
    ("ideas", &["idea-catalog"]),
    ("boards", &["board-catalog"]),
    ("outline", &["outline-catalog"]),
    ("readings", &["reading-copy-catalog"]),
    ("feedback", &["feedback-catalog", "watch-catalog"]),
    (
        "guests",
        &[
            "guest-invitation-catalog",
            "guest-catalog",
            "known-project-guest-catalog",
            "guest-project-names",
        ],
    ),
    (
        "invitations",
        &["invitation-catalog", "invitation-project-names"],
    ),
    ("assets", &["asset-project-names"]),
    ("blocks", &["block-project-names"]),
    (
        "notifications",
        &["notice-catalog", "notification-project-names"],
    ),
    ("members", &["member-catalog", "member-project-trash"]),
    ("accounts", &["account-catalog", "account-project-trash"]),
];

/// The features a copy waits for while they send everything again.
const COPIED_FROM: [&str; 1] = ["projects"];

#[test]
fn every_list_and_feature_a_rebuild_names_is_worded() {
    // given: the names of every feature that rebuilds, of its lists and of the features copied from
    let named = REBUILT_LISTS
        .into_iter()
        .flat_map(|(feature, lists)| {
            iter::once(format!("rebuilds-feature-{feature}"))
                .chain(lists.iter().map(|list| format!("rebuild-of-{list}")))
        })
        .chain(
            COPIED_FROM
                .into_iter()
                .map(|owner| format!("rebuild-waiting-for-{owner}")),
        );

    // then: english words each of them
    for key in named {
        assert!(
            catalogue::knows(Language::English, &key),
            "{key} is not worded"
        );
    }
}

#[test]
fn a_message_a_fetched_catalogue_lacks_is_worded_in_english() {
    // given: a spanish catalogue from before a message was added
    catalogue::taken_in(
        Language::Spanish,
        "workspace-heading = Tus proyectos".to_owned(),
    );

    // when: the message it lacks is worded in spanish
    let worded = catalogue::worded(Language::Spanish, "masthead-views", None);

    // then: it is worded in english rather than shown by its name
    assert_eq!(worded, "Views");
}

#[test]
fn a_message_no_catalogue_has_is_not_known() {
    // given: german's catalogue fetched
    fetched(Language::German);

    // expect: a message worded is known and one never worded is not
    assert!(catalogue::knows(Language::German, "workspace-heading"));
    assert!(!catalogue::knows(Language::German, "nowhere-worded"));
}

#[test]
fn a_moment_is_told_in_the_own_order_of_each_language() {
    // given: a moment
    let mut args = FluentArgs::new();
    args.set("day", 10);
    args.set("month", 10);
    args.set("year", "2026");
    args.set("hour", "09");
    args.set("minute", "01");
    let told = |language| catalogue::worded(language, "moment", Some(&args));
    for language in Language::EVERY {
        fetched(language);
    }

    // then: each language tells it in its own order and marks
    assert_eq!(told(Language::English), "10 Oct 2026, 09:01");
    assert_eq!(told(Language::German), "10. Okt. 2026, 09:01");
    assert_eq!(told(Language::Spanish), "10 oct 2026, 09:01");
    assert_eq!(told(Language::French), "10 oct. 2026 à 09:01");
    assert_eq!(told(Language::Portuguese), "10 de out. de 2026, 09:01");
}

#[test]
fn a_message_no_catalogue_knows_shows_its_name() {
    // expect: a message never worded is shown by its name
    assert_eq!(
        catalogue::worded(Language::German, "nowhere-worded", None),
        "nowhere-worded"
    );
}
