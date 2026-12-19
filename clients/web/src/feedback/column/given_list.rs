use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::column::FeedbackColumn;
use crate::feedback::column::{listed, note};
use crate::feedback::model::Feedback;
use crate::feedback::piece_shown;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// How the feedback everyone submitted is shown: what is left to do, what is done, or each reader's together.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Showing {
    NotDone,
    Done,
    ByReader,
}

/// A list of what was given in the column, the comments or the remarks: folded open or away,
/// and shown as chosen, what is not done, what is done, or each reader's together.
/// Built once, it unfolds and turns to a piece asked to be shown in the column, where it holds that piece.
#[derive(Clone, Copy)]
struct GivenList {
    pieces: Memo<Vec<Feedback>>,
    column: FeedbackColumn,
    showing: RwSignal<Showing>,
    open: RwSignal<bool>,
    done: Memo<usize>,
}

impl GivenList {
    fn of(pieces: Memo<Vec<Feedback>>, column: FeedbackColumn) -> Self {
        let list = Self {
            pieces,
            column,
            showing: RwSignal::new(Showing::NotDone),
            open: RwSignal::new(true),
            done: Memo::new(move |_| {
                pieces.with(|pieces| pieces.iter().filter(|piece| piece.done).count())
            }),
        };
        list.show_what_is_asked();

        list
    }

    /// Where a piece asked to be shown lies in this list, the list unfolds and shows what it is among: done or not done.
    fn show_what_is_asked(self) {
        Effect::new(move |_| {
            let Some(asked) = self.column.asked.get() else {
                return;
            };
            let done = self.pieces.with_untracked(|pieces| {
                pieces
                    .iter()
                    .find(|piece| piece.id == asked)
                    .map(|piece| piece.done)
            });
            if let Some(done) = done {
                let wanted = if done {
                    Showing::Done
                } else {
                    Showing::NotDone
                };
                if self.showing.get_untracked() != wanted {
                    self.showing.set(wanted);
                }
                if !self.open.get_untracked() {
                    self.open.set(true);
                }
            }
        });
    }

    fn count(self) -> String {
        self.pieces.with(Vec::len).to_string()
    }

    /// The pieces given, as chosen: the choice of what is shown, and what it shows;
    /// each reader's together only where it is offered.
    fn shown_as_chosen(self, offered_by_reader: bool) -> impl IntoView {
        (
            html::div().class("showing").child(
                crate::shared::components::button_group::button_group(
                    speech::said("feedback-showing"),
                    self.choices(offered_by_reader),
                ),
            ),
            move || match self.showing.get() {
                Showing::ByReader => self.by_reader().into_any(),
                kept => self.done_or_not(kept == Showing::Done).into_any(),
            },
        )
    }

    /// The choices of what is shown, those not done and those done with how many there are, and each reader's.
    fn choices(self, offered_by_reader: bool) -> impl IntoView {
        let (pieces, showing, done) = (self.pieces, self.showing, self.done);
        let choice = move |shown: Showing, said: Signal<String>| {
            crate::shared::components::button_group::group_button(
                Signal::derive(move || showing.get() == shown),
                move || showing.set(shown),
                said,
                None,
            )
        };

        (
            choice(
                Showing::NotDone,
                Signal::derive(move || {
                    speech::say_with(
                        "feedback-not-done",
                        &[("count", (pieces.with(Vec::len) - done.get()).into())],
                    )
                }),
            ),
            choice(
                Showing::Done,
                Signal::derive(move || {
                    speech::say_with("feedback-done", &[("count", done.get().into())])
                }),
            ),
            offered_by_reader.then(|| {
                choice(
                    Showing::ByReader,
                    Signal::derive(|| speech::say("feedback-by-reader")),
                )
            }),
        )
    }

    /// The pieces done, or those not done, saying so where there are none.
    fn done_or_not(self, wanted: bool) -> impl IntoView {
        let pieces = self.pieces;
        let shown = Memo::new(move |_| pieces.with(|pieces| listed::done_among(pieces, wanted)));

        (
            move || {
                shown.with(Vec::is_empty).then(|| {
                    html::p()
                        .class("nothing-yet")
                        .child(speech::said(if wanted {
                            "feedback-none-done"
                        } else {
                            "feedback-none-not-done"
                        }))
                })
            },
            note::notes(shown, self.column),
        )
    }

    /// Each reader's feedback together, under their name, in the order they first gave any.
    fn by_reader(self) -> impl IntoView {
        let pieces = self.pieces;
        let readers = Memo::new(move |_| {
            pieces.with(|pieces| {
                crate::feedback::column::listed::in_order_of_first(pieces, piece_shown::writer_of)
            })
        });

        For(ForProps::builder()
            .each(move || readers.get())
            .key(Clone::clone)
            .children(move |reader| self.of_reader(reader))
            .build())
    }

    fn of_reader(self, reader: String) -> impl IntoView {
        let pieces = self.pieces;
        let named = StoredValue::new(reader.clone());
        let theirs = Memo::new(move |_| {
            pieces.with(|pieces| {
                named.with_value(|named| {
                    crate::feedback::column::listed::written_by(
                        pieces,
                        named,
                        piece_shown::writer_of,
                    )
                })
            })
        });

        html::section()
            .class("reader")
            .attr("aria-label", reader.clone())
            .child((html::h3().child(reader), note::notes(theirs, self.column)))
    }
}

/// The feedback everyone submitted, under its count, shown as chosen.
pub(super) fn given_feedback(given: Memo<Vec<Feedback>>, column: FeedbackColumn) -> impl IntoView {
    let list = GivenList::of(given, column);

    html::section()
        .class("given")
        .attr("aria-label", speech::said("feedback-given-named"))
        .child((
            folding(
                move || speech::say_with("feedback-given", &[("count", list.count().into())]),
                list.open,
            ),
            move || {
                list.open
                    .get()
                    .then(|| list.shown_as_chosen(column.allowed.seeing_others))
            },
        ))
}

/// A heading that folds away what stands under it, open at first, its count beside its name.
fn folding(
    named: impl Fn() -> String + Send + Sync + 'static,
    open: RwSignal<bool>,
) -> impl IntoView {
    html::h2().class("folding").child(
        html::button()
            .r#type("button")
            .attr("aria-expanded", move || open.get().to_string())
            .on(ev::click, move |_| open.update(|open| *open = !*open))
            .child((icons::mark(Icon::Chevron), html::span().child(named))),
    )
}

/// The remarks the authors left on the copy, above the feedback, for every reader of it.
/// Whoever may mark them done chooses between those not done and those done, as with the feedback;
/// a guest finds them all together as what the authors say, nothing of them marked.
pub(super) fn remarks_given(remarks: Memo<Vec<Feedback>>, column: FeedbackColumn) -> impl IntoView {
    let list = GivenList::of(remarks, column);
    let (named, title) = match column.allowed.seeing_others {
        true => ("feedback-remarks-named", "feedback-remarks"),
        false => (
            "feedback-from-the-authors-named",
            "feedback-from-the-authors",
        ),
    };

    html::section()
        .class("given remarks")
        .attr("aria-label", speech::said(named))
        .child((
            folding(
                move || speech::say_with(title, &[("count", list.count().into())]),
                list.open,
            ),
            move || {
                list.open.get().then(|| match column.allowed.marking.get() {
                    true => list.shown_as_chosen(false).into_any(),
                    false => note::notes(remarks, column).into_any(),
                })
            },
        ))
}
