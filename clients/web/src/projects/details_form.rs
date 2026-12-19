use fluent_bundle::FluentArgs;
use leptos::html::{self, Input};
use leptos::prelude::*;
use leptos::{IntoView, ev};

use crate::projects::languages::BOOK_LANGUAGES;
use crate::projects::model::ProjectDetails;
use crate::speech;
use crate::speech::Speech;
use quotation::QuotationMarks;

#[derive(Clone, Copy)]
pub struct DetailsDraft {
    pub title: RwSignal<String>,
    pub language: RwSignal<String>,
    pub quotation: RwSignal<String>,
    pub description: RwSignal<String>,
}

impl DetailsDraft {
    pub fn of(title: RwSignal<String>, details: &ProjectDetails) -> Self {
        Self {
            title,
            language: RwSignal::new(details.language.clone().unwrap_or_default()),
            quotation: RwSignal::new(
                details
                    .quotation
                    .map(|style| style.name().to_owned())
                    .unwrap_or_default(),
            ),
            description: RwSignal::new(details.description.clone()),
        }
    }

    pub fn details(self) -> ProjectDetails {
        ProjectDetails {
            language: Some(self.language.get_untracked()).filter(|chosen| !chosen.is_empty()),
            quotation: QuotationMarks::named(&self.quotation.get_untracked()),
            description: self.description.get_untracked(),
        }
    }
}

pub fn details_fields(
    draft: DetailsDraft,
    title: NodeRef<Input>,
    edited: impl Fn() + Copy + Send + Sync + 'static,
    submit: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    Effect::new(move || {
        if let Some(field) = title.get() {
            let _ = field.focus();
            field.select();
        }
    });

    (
        crate::projects::details_form::title_field(draft, title, edited, submit),
        crate::projects::details_form::language_field(draft),
        crate::projects::details_form::quotation_field(draft),
        crate::projects::details_form::description_field(draft),
    )
}

fn title_field(
    draft: DetailsDraft,
    title: NodeRef<Input>,
    edited: impl Fn() + Copy + Send + Sync + 'static,
    submit: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(speech::said("details-title")),
        html::input()
            .r#type("text")
            .node_ref(title)
            .prop("value", move || draft.title.get())
            .on(ev::input, move |event| {
                edited();
                draft.title.set(event_target_value(&event));
            })
            .on(ev::keydown, move |event| {
                if event.key() == "Enter" {
                    submit();
                }
            }),
    ))
}

fn language_field(draft: DetailsDraft) -> impl IntoView {
    let speech = expect_context::<Speech>();

    html::label().class("field").child((
        html::span().child(speech::said("details-book-language")),
        html::select()
            .on(ev::change, move |event| {
                draft.language.set(event_target_value(&event))
            })
            .child((
                html::option()
                    .value("")
                    .prop("selected", move || draft.language.get().is_empty())
                    .child(speech::said("details-book-language-unset")),
                BOOK_LANGUAGES
                    .iter()
                    .map(|tag| {
                        html::option()
                            .value(*tag)
                            .prop("selected", move || draft.language.get() == *tag)
                            .child(move || speech.say(&format!("book-language-{tag}")))
                    })
                    .collect::<Vec<_>>(),
            )),
        html::small().child(speech::said("details-book-language-hint")),
    ))
}

fn quotation_field(draft: DetailsDraft) -> impl IntoView {
    let speech = expect_context::<Speech>();

    html::label().class("field").child((
        html::span().child(speech::said("details-quotation")),
        html::select()
            .on(ev::change, move |event| {
                draft.quotation.set(event_target_value(&event))
            })
            .child((
                html::option()
                    .value("")
                    .prop("selected", move || draft.quotation.get().is_empty())
                    .child(move || {
                        let language = draft.language.get();
                        let mut args = FluentArgs::new();
                        args.set(
                            "marks",
                            crate::projects::details_form::marks_of(&language).shown(),
                        );

                        speech.say_with_args("details-quotation-as-the-language-has-it", &args)
                    }),
                QuotationMarks::ALL
                    .iter()
                    .map(|style| {
                        let style = *style;

                        html::option()
                            .value(style.name())
                            .prop("selected", move || draft.quotation.get() == style.name())
                            .child(style.shown())
                    })
                    .collect::<Vec<_>>(),
            )),
        html::small().child(speech::said("details-quotation-hint")),
    ))
}

/// The quotation marks a book in the language chosen has, where none are chosen; no language chosen is none.
fn marks_of(language: &str) -> QuotationMarks {
    QuotationMarks::of_language(Some(language).filter(|tag| !tag.is_empty()))
}

fn description_field(draft: DetailsDraft) -> impl IntoView {
    html::label().class("field").child((
        html::span().child(speech::said("details-description")),
        html::textarea()
            .attr("rows", "3")
            .attr(
                "placeholder",
                speech::said("details-description-placeholder"),
            )
            .prop("value", move || draft.description.get())
            .on(ev::input, move |event| {
                draft.description.set(event_target_value(&event))
            }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_language_chosen_has_the_marks_of_no_language() {
        // expect: an empty choice is as no language at all
        assert_eq!(
            crate::projects::details_form::marks_of(""),
            QuotationMarks::of_language(None)
        );
        // and: a language chosen has its own marks
        assert_eq!(
            crate::projects::details_form::marks_of("de"),
            QuotationMarks::of_language(Some("de"))
        );
    }
}
