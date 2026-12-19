use std::collections::{HashMap, HashSet};

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::drawer;
use crate::drawer::{Drawer, Edge, Inside};
use crate::feedback::column::Commenting;
use crate::icons;
use crate::icons::Icon;
use crate::outline::model::SectionId;
use crate::readings::model::{Book, OutlinedSection};
use crate::speech;

/// The id of the contents' drawer, which the button that opens it controls.
pub(crate) const CONTENTS: &str = "reading-contents";

/// A section in the contents: how deep it lies, its title, whether sections lie under it, and whether those are folded away;
/// in a copy, how many comments in it are not done yet, those under it too while it is folded.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Listed {
    section: SectionId,
    depth: u8,
    title: String,
    nests: bool,
    folded: bool,
    not_done: usize,
}

/// The contents, as in the writing view: the sections only, each folding away the sections under it,
/// and all of them folded or unfolded at once; in a copy, each counts the comments in it not done yet.
#[derive(Clone, Copy)]
pub(crate) struct Contents {
    rail: Drawer,
    folded: RwSignal<HashSet<SectionId>>,
    /// The sections that others lie under.
    nesting: Memo<HashSet<SectionId>>,
    listed: Memo<Vec<Listed>>,
}

impl Contents {
    pub(crate) fn of(book: RwSignal<Option<Book>>, rail: Drawer, commenting: Commenting) -> Self {
        let folded = RwSignal::new(HashSet::<SectionId>::new());
        let nesting = Memo::new(move |_| {
            book.with(|held| {
                held.as_ref()
                    .map(|held| crate::readings::contents::nesting_in(&held.sections))
                    .unwrap_or_default()
            })
        });
        let not_done = Memo::new(move |_| {
            book.get()
                .map(|book| commenting.not_done_by_section(&book))
                .unwrap_or_default()
        });
        let listed = Memo::new(move |_| {
            let nesting = nesting.get();
            not_done.with(|not_done| {
                folded.with(|folded| {
                    book.with(|held| {
                        let sections = held.as_ref().map_or(&[][..], |held| &held.sections[..]);

                        crate::readings::contents::listed_in(sections, &nesting, folded, not_done)
                    })
                })
            })
        });

        Self {
            rail,
            folded,
            nesting,
            listed,
        }
    }

    fn all_unfolded(self) -> bool {
        self.folded.with(HashSet::is_empty)
    }

    fn all_folded(self) -> bool {
        let nesting = self.nesting.get();
        self.folded
            .with(|folded| nesting.iter().all(|section| folded.contains(section)))
    }

    fn unfold_all(self) {
        self.folded.set(HashSet::new());
    }

    fn fold_all(self) {
        self.folded.set(self.nesting.get_untracked());
    }

    /// Folds away the sections under one, or unfolds them.
    fn turn(self, section: &SectionId) {
        self.folded.update(|folded| {
            if !folded.remove(section) {
                folded.insert(section.clone());
            }
        });
    }

    pub(crate) fn view(self) -> impl IntoView {
        drawer::drawer(
            self.rail,
            Edge::Left,
            || speech::say("contents"),
            Inside {
                id: CONTENTS,
                named: speech::said("contents").into(),
                called: "contents",
                head: self.head(),
                body: html::ol()
                    .class("rail-entries")
                    .child(For(ForProps::builder()
                        .each(move || self.listed.get())
                        .key(Clone::clone)
                        .children(move |listed| self.entry(listed))
                        .build())),
            },
        )
    }

    /// The name of the contents, and folding all sections or unfolding them.
    fn head(self) -> impl IntoView {
        (
            html::p().class("tally").child(speech::said("contents")),
            html::button()
                .r#type("button")
                .class("fold-all")
                .attr("aria-label", speech::said("contents-unfold-all"))
                .attr("title", speech::said("contents-unfold-all"))
                .disabled(move || self.all_unfolded())
                .on(ev::click, move |_| self.unfold_all())
                .child(icons::mark(Icon::UnfoldAll)),
            html::button()
                .r#type("button")
                .class("fold-all")
                .attr("aria-label", speech::said("contents-fold-all"))
                .attr("title", speech::said("contents-fold-all"))
                .disabled(move || self.all_folded())
                .on(ev::click, move |_| self.fold_all())
                .child(icons::mark(Icon::FoldAll)),
        )
    }

    fn entry(self, listed: Listed) -> impl IntoView {
        let shown = match listed.title.trim() {
            "" => speech::say("heading-untitled"),
            _ => listed.title.clone(),
        };
        let section = StoredValue::new(listed.section);

        html::li()
            .class("rail-section")
            .style(("--depth", listed.depth.to_string()))
            .child((
                listed
                    .nests
                    .then(|| self.fold_button(section, !listed.folded, &shown)),
                html::button()
                    .r#type("button")
                    .class("rail-entry")
                    .on(ev::click, move |_| {
                        section.with_value(|section| {
                            crate::readings::contents::go_to(section, self.rail);
                        });
                    })
                    .child((
                        html::span().class("title").child(shown),
                        crate::readings::contents::not_done_count(listed.not_done),
                    )),
            ))
    }

    fn fold_button(
        self,
        section: StoredValue<SectionId>,
        unfolded: bool,
        shown: &str,
    ) -> impl IntoView + use<> {
        html::button()
            .r#type("button")
            .class("fold")
            .attr("aria-expanded", unfolded.to_string())
            .attr(
                "aria-label",
                if unfolded {
                    speech::say_about("outline-fold", "section", shown)
                } else {
                    speech::say_about("contents-unfold", "section", shown)
                },
            )
            .on(ev::click, move |_| {
                section.with_value(|section| self.turn(section));
            })
            .child(icons::mark(if unfolded {
                Icon::Open
            } else {
                Icon::Closed
            }))
    }
}

/// How many comments in a section are not done yet, where there are any.
fn not_done_count(not_done: usize) -> Option<impl IntoView> {
    (not_done > 0).then(|| {
        let mut args = FluentArgs::new();
        args.set("count", not_done);

        html::span()
            .class("not-done")
            .attr(
                "aria-label",
                speech::say_with_args("contents-not-done", &args),
            )
            .attr("title", speech::say_with_args("contents-not-done", &args))
            .child(not_done.to_string())
    })
}

/// The sections that others lie under: each followed by one deeper than itself.
fn nesting_in(sections: &[OutlinedSection]) -> HashSet<SectionId> {
    sections
        .windows(2)
        .filter(|pair| pair[1].depth > pair[0].depth)
        .map(|pair| pair[0].section.clone())
        .collect()
}

/// The sections the contents list: those under a folded section are left out,
/// and what they count not done is added to the folded section's own.
fn listed_in(
    sections: &[OutlinedSection],
    nesting: &HashSet<SectionId>,
    folded: &HashSet<SectionId>,
    not_done: &HashMap<SectionId, usize>,
) -> Vec<Listed> {
    let mut listed: Vec<Listed> = Vec::new();
    let mut folded_below: Option<u8> = None;
    for outlined in sections {
        let counted = not_done.get(&outlined.section).copied().unwrap_or(0);
        if folded_below.is_some_and(|depth| outlined.depth > depth) {
            if let Some(shut) = listed.last_mut() {
                shut.not_done += counted;
            }
            continue;
        }
        let nests = nesting.contains(&outlined.section);
        let shut = nests && folded.contains(&outlined.section);
        folded_below = shut.then_some(outlined.depth);
        listed.push(Listed {
            section: outlined.section.clone(),
            depth: outlined.depth,
            title: outlined.title.clone(),
            nests,
            folded: shut,
            not_done: counted,
        });
    }

    listed
}

/// Brings a section's heading to the top, and puts the contents away where they lie over the text.
fn go_to(section: &SectionId, rail: Drawer) {
    let heading_id = crate::readings::book_text::heading_id(section);
    if let Some(heading) = document().get_element_by_id(&heading_id) {
        let at_the_top = ScrollIntoViewOptions::new();
        at_the_top.set_block(ScrollLogicalPosition::Start);
        heading.scroll_into_view_with_scroll_into_view_options(&at_the_top);
    }
    if crate::readings::view::lying_over_the_text() {
        rail.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_section(id: &str, depth: u8) -> OutlinedSection {
        OutlinedSection {
            section: SectionId::from(id.to_owned()),
            depth,
            title: id.to_uppercase(),
            scenes: Vec::new(),
        }
    }

    fn ids(ids: &[&str]) -> HashSet<SectionId> {
        ids.iter()
            .map(|id| SectionId::from((*id).to_owned()))
            .collect()
    }

    fn listed_as(listed: &[Listed]) -> Vec<(String, bool, bool, usize)> {
        listed
            .iter()
            .map(|listed| {
                (
                    listed.section.to_string(),
                    listed.nests,
                    listed.folded,
                    listed.not_done,
                )
            })
            .collect()
    }

    #[test]
    fn a_section_nests_where_the_next_one_lies_deeper() {
        // given: a part with two chapters, the second with a scene section under it, and an epilogue
        let sections = [
            a_section("part", 0),
            a_section("one", 1),
            a_section("two", 1),
            a_section("inside", 2),
            a_section("epilogue", 0),
        ];

        // when: the sections that others lie under are found
        let nesting = nesting_in(&sections);

        // then: the part and the second chapter nest, and nothing else
        assert_eq!(nesting, ids(&["part", "two"]));
    }

    #[test]
    fn the_contents_list_every_section_while_nothing_is_folded() {
        // given: a part with a chapter under it, with two comments not done in the chapter
        let sections = [a_section("part", 0), a_section("one", 1)];
        let not_done = HashMap::from([(SectionId::from("one".to_owned()), 2)]);

        // when: the contents are listed with nothing folded
        let listed = listed_in(&sections, &ids(&["part"]), &HashSet::new(), &not_done);

        // then: both are listed, each with its own count
        assert_eq!(
            listed_as(&listed),
            vec![
                ("part".to_owned(), true, false, 0),
                ("one".to_owned(), false, false, 2),
            ]
        );
    }

    #[test]
    fn a_folded_section_hides_those_under_it_and_counts_what_they_leave_undone() {
        // given: a part with two chapters under it and an epilogue, comments not done in each
        let sections = [
            a_section("part", 0),
            a_section("one", 1),
            a_section("two", 1),
            a_section("epilogue", 0),
        ];
        let not_done = HashMap::from([
            (SectionId::from("part".to_owned()), 1),
            (SectionId::from("one".to_owned()), 2),
            (SectionId::from("two".to_owned()), 3),
            (SectionId::from("epilogue".to_owned()), 4),
        ]);

        // when: the contents are listed with the part folded
        let listed = listed_in(&sections, &ids(&["part"]), &ids(&["part"]), &not_done);

        // then: the chapters are left out, their counts added to the part's, and the epilogue follows
        assert_eq!(
            listed_as(&listed),
            vec![
                ("part".to_owned(), true, true, 6),
                ("epilogue".to_owned(), false, false, 4),
            ]
        );
    }

    #[test]
    fn a_section_folded_with_nothing_under_it_is_not_shown_folded() {
        // given: two chapters side by side, the first held as folded
        let sections = [a_section("one", 1), a_section("two", 1)];

        // when: the contents are listed
        let listed = listed_in(&sections, &HashSet::new(), &ids(&["one"]), &HashMap::new());

        // then: both are listed, neither folded
        assert_eq!(
            listed_as(&listed),
            vec![
                ("one".to_owned(), false, false, 0),
                ("two".to_owned(), false, false, 0),
            ]
        );
    }
}
