pub(crate) mod catalogue;
#[cfg(test)]
mod catalogue_tests;
pub mod language;
pub mod picker;

use std::cell::Cell;

use fluent_bundle::{FluentArgs, FluentValue};
use leptos::prelude::*;
use leptos::task;

use crate::kept;
use crate::speech::language::Language;

const SPOKEN: &str = "weaveling.language";

thread_local! {
    /// The language the page speaks, for words asked for outside its components.
    static SPOKEN_ON_THE_PAGE: Cell<Language> = const { Cell::new(Language::English) };
}

#[derive(Clone, Copy)]
pub struct Speech {
    spoken: RwSignal<Language>,
    /// The language last asked for, spoken already or on its way.
    asked: StoredValue<Language>,
}

/// Fetches the catalogue of the page's language before anything is shown.
pub async fn readied() {
    catalogue::fetched(first_spoken()).await;
}

fn first_spoken() -> Language {
    kept::recall(SPOKEN)
        .and_then(|tag| Language::told(&tag))
        .unwrap_or_else(crate::speech::language::the_reader_s)
}

impl Speech {
    pub fn heard() -> Self {
        let spoken = first_spoken();
        mark_the_page(spoken);
        SPOKEN_ON_THE_PAGE.set(spoken);

        Self {
            spoken: RwSignal::new(spoken),
            asked: StoredValue::new(spoken),
        }
    }

    pub fn language(self) -> Language {
        self.spoken.get()
    }

    /// Switches to the language once its catalogue is fetched.
    /// If the catalogue cannot be fetched, the current language stays.
    /// A language already asked for is not asked for again, so its catalogue is fetched once.
    pub fn speak(self, language: Language) {
        if self.asked.get_value() == language {
            return;
        }
        self.asked.set_value(language);
        task::spawn_local(async move {
            if !catalogue::fetched(language).await {
                if self.asked.get_value() == language {
                    self.asked.set_value(self.spoken.get_untracked());
                }
                return;
            }
            self.spoken.set(language);
            SPOKEN_ON_THE_PAGE.set(language);
            kept::keep(SPOKEN, language.tag());
            mark_the_page(language);
        });
    }

    pub fn say(self, message: &str) -> String {
        crate::speech::catalogue::worded(self.spoken.get(), message, None)
    }

    pub fn say_with_args(self, message: &str, args: &FluentArgs) -> String {
        crate::speech::catalogue::worded(self.spoken.get(), message, Some(args))
    }

    /// Says a message with the values it names, as `("name", value.into())` pairs.
    pub fn say_with(self, message: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        let args = crate::speech::arguments(args);

        crate::speech::catalogue::worded(self.spoken.get(), message, Some(&args))
    }

    pub fn knows(self, message: &str) -> bool {
        catalogue::knows(self.spoken.get(), message)
    }
}

pub fn say(message: &str) -> String {
    crate::speech::catalogue::worded(spoken_here(), message, None)
}

pub fn say_with_args(message: &str, args: &FluentArgs) -> String {
    crate::speech::catalogue::worded(spoken_here(), message, Some(args))
}

/// Says a message with the values it names, as `("name", value.into())` pairs.
pub fn say_with(message: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    let args = crate::speech::arguments(args);

    crate::speech::catalogue::worded(spoken_here(), message, Some(&args))
}

fn arguments<'a>(args: &[(&str, FluentValue<'a>)]) -> FluentArgs<'a> {
    args.iter()
        .map(|(name, value)| ((*name).to_owned(), value.clone()))
        .collect()
}

pub fn say_about(message: &str, name: &str, value: &str) -> String {
    let mut args = FluentArgs::new();
    args.set(name.to_owned(), value.to_owned());

    crate::speech::catalogue::worded(spoken_here(), message, Some(&args))
}

/// The language spoken where the words are asked for.
/// Outside the page's components, as in a task that ends later, that is the page's language.
pub fn spoken_here() -> Language {
    use_context::<Speech>().map_or_else(|| SPOKEN_ON_THE_PAGE.get(), Speech::language)
}

pub fn said(message: &'static str) -> impl Fn() -> String + Copy + Send + Sync + 'static {
    let speech = expect_context::<Speech>();

    move || speech.say(message)
}

fn mark_the_page(language: Language) {
    if let Some(page) = document().document_element() {
        _ = page.set_attribute("lang", language.tag());
    }
}
