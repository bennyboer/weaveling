use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::marks;
use crate::feedback::marks::MarksWhileWriting;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::side::Side;
use crate::writing::word_count::Counted;

const SETTLE: Duration = Duration::from_millis(500);

pub fn status_note(desk: WritingDesk) -> impl IntoView {
    StatusNote::of(desk).view()
}

/// The note at the foot of the desk: focus, the marks, the set-up and settings, the words counted,
/// and whether everything is saved. Built once, it follows the saving, and shows it settled a while after.
#[derive(Clone, Copy)]
struct StatusNote {
    desk: WritingDesk,
    shown_saving: RwSignal<bool>,
    settling: StoredValue<Option<TimeoutHandle>>,
}

impl StatusNote {
    fn of(desk: WritingDesk) -> Self {
        let note = Self {
            desk,
            shown_saving: RwSignal::new(false),
            settling: StoredValue::new(None),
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

        html::div().class("status-note").child((
            html::button()
                .r#type("button")
                .class("enter-focus")
                .attr("aria-label", speech::said("status-focus"))
                .attr("title", speech::said("status-focus-hint"))
                .attr("aria-pressed", move || desk.focus.is_on().to_string())
                .on(ev::click, move |_| desk.focus.toggle())
                .child(icons::mark(Icon::Focus)),
            use_context::<MarksWhileWriting>()
                .map(|MarksWhileWriting(shown)| marks::marks_switch(shown)),
            crate::shared::components::text_set_up::set_up_button(desk.set_up),
            html::button()
                .r#type("button")
                .class("open-settings")
                .attr("aria-label", speech::said("writing-settings"))
                .attr("title", speech::said("writing-settings"))
                .on(ev::click, move |_| desk.settings.open())
                .child(icons::mark(Icon::Settings)),
            self.word_count(),
            self.save_state(),
        ))
    }

    /// The words in the book or the section, switched by a click; on the loose side, the words outside the book.
    fn word_count(self) -> AnyView {
        let desk = self.desk;

        match desk.side {
            Side::Book => html::button()
                .r#type("button")
                .class("word-count")
                .attr("title", move || match desk.word_count.counted() {
                    Counted::Section => speech::say("count-whole-book"),
                    Counted::Book => speech::say("count-section"),
                })
                .on(ev::click, move |_| desk.word_count.toggle())
                .child(move || counted(desk))
                .into_any(),
            Side::Loose => html::span()
                .class("word-count")
                .child(move || {
                    let words = desk.word_count.words_in(&desk.loose.in_order());

                    speech::say_with(
                        "words-not-in-the-book",
                        &[("words", in_words(words).into())],
                    )
                })
                .into_any(),
        }
    }

    fn save_state(self) -> impl IntoView {
        let shown_saving = self.shown_saving;

        html::span()
            .class("save-state")
            .attr("title", move || {
                speech::say(if shown_saving.get() {
                    "saving"
                } else {
                    "all-saved"
                })
            })
            .child(move || {
                if shown_saving.get() {
                    (
                        icons::mark(Icon::Saving),
                        html::span().class("said").child(speech::said("saving")),
                    )
                } else {
                    (
                        icons::mark(Icon::Saved),
                        html::span().class("said").child(speech::said("all-saved")),
                    )
                }
            })
    }
}

fn counted(desk: WritingDesk) -> String {
    let words = in_words(desk.word_count.words());

    match desk.word_count.counted() {
        Counted::Book => speech::say_with("words-in-the-book", &[("words", words.as_str().into())]),
        Counted::Section => match desk
            .writing_in
            .section()
            .and_then(|section| desk.structure.title_of(&section))
            .filter(|title| !title.trim().is_empty())
        {
            Some(title) => speech::say_with(
                "words-in-section",
                &[("words", words.into()), ("section", title.into())],
            ),
            None => speech::say_with("words-in-this-section", &[("words", words.as_str().into())]),
        },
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
