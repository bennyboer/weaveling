use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::marks;
use crate::feedback::marks::MarksWhileWriting;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::history::Walking;
use crate::writing::side::Side;
use crate::writing::word_count::Counted;

const SETTLE: Duration = Duration::from_millis(500);
const TOOLS: &str = "status-tools";

pub fn status_note(desk: WritingDesk) -> impl IntoView {
    StatusNote::of(desk).view()
}

/// The note at the foot of the desk. At its left are the tools: focus, the marks, the set-up and settings.
/// At its right are undo and redo, the words counted, and whether everything is saved.
/// On a phone the tools leave the bar: a button at its end opens them in a sheet above it.
/// Built once, it follows the saving, and shows it settled a while after.
#[derive(Clone, Copy)]
struct StatusNote {
    desk: WritingDesk,
    shown_saving: RwSignal<bool>,
    settling: StoredValue<Option<TimeoutHandle>>,
    sheet_open: RwSignal<bool>,
    sheet: Disclosure,
}

impl StatusNote {
    fn of(desk: WritingDesk) -> Self {
        let sheet_open = RwSignal::new(false);
        let note = Self {
            desk,
            shown_saving: RwSignal::new(false),
            settling: StoredValue::new(None),
            sheet_open,
            sheet: Disclosure::over(
                sheet_open.into(),
                move || sheet_open.update(|open| *open = !*open),
                move || sheet_open.set(false),
            ),
        };
        note.follow_the_saving();

        note
    }

    fn follow_the_saving(self) {
        let (shown_saving, settling) = (self.shown_saving, self.settling);
        Effect::new(move || {
            let saving = self.desk.saving.is_saving();
            if let Some(handle) = settling.get_value() {
                handle.clear();
            }
            settling.set_value(None);
            if saving {
                shown_saving.set(true);
            } else {
                settling
                    .set_value(set_timeout(move || _ = shown_saving.try_set(false), SETTLE).ok());
            }
        });
        on_cleanup(move || {
            if let Some(handle) = settling.get_value() {
                handle.clear();
            }
        });
    }

    fn view(self) -> impl IntoView {
        let desk = self.desk;

        let (sheet, sheet_open) = (self.sheet, self.sheet_open);

        sheet
            .holder()
            .class("status-note")
            .class(("sheet-open", move || sheet_open.get()))
            .child((
                html::div().id(TOOLS).class("tools").child((
                    html::button()
                        .r#type("button")
                        .class("enter-focus")
                        .attr("aria-label", speech::said("status-focus"))
                        .attr("title", speech::said("status-focus-hint"))
                        .attr("aria-pressed", move || desk.focus.is_on().to_string())
                        .on(ev::click, move |_| {
                            sheet.close();
                            desk.focus.toggle();
                        })
                        .child(icons::mark(Icon::Focus)),
                    use_context::<MarksWhileWriting>()
                        .map(|MarksWhileWriting(shown)| marks::marks_switch(shown)),
                    crate::shared::components::text_set_up::set_up_button(desk.set_up),
                    html::button()
                        .r#type("button")
                        .class("open-settings")
                        .attr("aria-label", speech::said("writing-settings"))
                        .attr("title", speech::said("writing-settings"))
                        .on(ev::click, move |_| {
                            sheet.close();
                            desk.settings.open();
                        })
                        .child(icons::mark(Icon::Settings)),
                )),
                html::div().class("steps").child((
                    self.step_button(Walking::Back),
                    self.step_button(Walking::Forth),
                )),
                html::div().class("told").child((
                    self.word_count(),
                    self.save_state(),
                    sheet
                        .button()
                        .class("more")
                        .attr("aria-label", speech::said("status-more"))
                        .attr("title", speech::said("status-more"))
                        .attr("aria-controls", TOOLS)
                        .child(icons::mark(Icon::More)),
                )),
            ))
    }

    /// Undo or redo, as Ctrl+Z or Ctrl+Y would. It can't be pressed while there is no step to walk that way.
    fn step_button(self, walking: Walking) -> impl IntoView {
        let desk = self.desk;
        let (class, label, hint, icon) = match walking {
            Walking::Back => ("undo", "toast-undo", "undo-hint", Icon::Undo),
            Walking::Forth => ("redo", "toast-redo", "redo-hint", Icon::Redo),
        };

        html::button()
            .r#type("button")
            .class(class)
            .attr("aria-label", speech::said(label))
            .attr("title", speech::said(hint))
            .prop("disabled", move || !desk.history.may_walk(walking))
            .on(ev::click, move |_| {
                crate::writing::history::walk(desk, walking)
            })
            .child(icons::mark(icon))
    }

    /// The words in the work or the section, switched by a click; on the loose side, the words outside the work.
    fn word_count(self) -> AnyView {
        let desk = self.desk;

        match desk.side {
            Side::Work => html::button()
                .r#type("button")
                .class("word-count")
                .attr("title", move || {
                    match (desk.word_count.counted(), desk.walk.shown().section()) {
                        (Counted::Section, None) => speech::say("count-whole-work"),
                        (Counted::Section, Some(_)) => speech::say("count-section-shown"),
                        (Counted::Work, _) => speech::say("count-section"),
                    }
                })
                .on(ev::click, move |_| desk.word_count.toggle())
                .child(move || counted(desk))
                .into_any(),
            Side::Loose => html::span()
                .class("word-count")
                .child(move || {
                    let words = desk.word_count.words_in(&desk.loose.in_order());

                    speech::say_with(
                        "words-not-in-the-work",
                        &[("words", in_words(words).into())],
                    )
                })
                .into_any(),
        }
    }

    /// Whether everything is saved. Both ways of telling it take their place at once, one of them hidden,
    /// so the note keeps its width as the saving comes and goes, and nothing beside it moves.
    fn save_state(self) -> impl IntoView {
        let shown_saving = self.shown_saving;
        let told = move |saving: bool, icon: Icon, said: &'static str| {
            html::span()
                .class(move || {
                    if shown_saving.get() == saving {
                        "shown"
                    } else {
                        "kept"
                    }
                })
                .attr("aria-hidden", move || {
                    (shown_saving.get() != saving).then_some("true")
                })
                .child((
                    icons::mark(icon),
                    html::span().class("said").child(speech::said(said)),
                ))
        };

        html::span()
            .class("save-state")
            .attr("title", move || {
                speech::say(if shown_saving.get() {
                    "saving"
                } else {
                    "all-saved"
                })
            })
            .child((
                told(true, Icon::Saving, "saving"),
                told(false, Icon::Saved, "all-saved"),
            ))
    }
}

fn counted(desk: WritingDesk) -> String {
    let words = in_words(desk.word_count.words());
    let section = match desk.word_count.counted() {
        Counted::Work => match desk.walk.shown().section() {
            None => {
                return speech::say_with("words-in-the-work", &[("words", words.as_str().into())]);
            }
            shown => shown,
        },
        Counted::Section => desk.writing_in.section(),
    };

    match section
        .and_then(|section| desk.structure.title_of(&section))
        .filter(|title| !title.trim().is_empty())
    {
        Some(title) => speech::say_with(
            "words-in-section",
            &[("words", words.into()), ("section", title.into())],
        ),
        None => speech::say_with("words-in-this-section", &[("words", words.as_str().into())]),
    }
}

fn in_words(count: usize) -> String {
    let digits = count.to_string();
    let grouped = digits
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join(&speech::say("digit-group"));
    speech::say_with(
        "words",
        &[("count", count.into()), ("shown", grouped.into())],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_word_is_told_as_one() {
        // expect: a single word in the singular
        assert_eq!(in_words(1), "1 word");
    }

    #[test]
    fn many_words_are_grouped_by_thousands() {
        // expect: any other count in the plural, its thousands set apart by commas
        assert_eq!(in_words(0), "0 words");
        assert_eq!(in_words(999), "999 words");
        assert_eq!(in_words(1_234_567), "1,234,567 words");
    }
}
