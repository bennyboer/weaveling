use std::cell::OnceCell;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use gloo_net::http::Request;
use leptos::logging::warn;
use unic_langid::LanguageIdentifier;
use wasm_bindgen::prelude::wasm_bindgen;
use web_sys::RequestCache;

use crate::speech::language::Language;

#[wasm_bindgen(raw_module = "../js/shell.js")]
extern "C" {
    /// Where a language's catalogue is found: in the folder of the build this tab runs,
    /// so its words always match the build's messages.
    #[wasm_bindgen(js_name = catalogueAt)]
    fn catalogue_at(tag: &str) -> String;
}

thread_local! {
    pub(super) static CATALOGUES: [OnceCell<FluentBundle<FluentResource>>; Language::EVERY.len()] =
        Default::default();
}

/// Words a message in a language.
/// A message its catalogue does not have yet, as one fetched before the client was updated, is worded in English.
pub fn worded(language: Language, message: &str, args: Option<&FluentArgs>) -> String {
    match worded_in(language, message, args) {
        Some(worded) => worded,
        None => {
            if language == Language::English {
                return message.to_owned();
            }

            worded(Language::English, message, args)
        }
    }
}

fn worded_in(language: Language, message: &str, args: Option<&FluentArgs>) -> Option<String> {
    in_the_catalogue_of(language, |catalogue| {
        let pattern = catalogue
            .get_message(message)
            .and_then(|found| found.value())?;
        let mut errors = Vec::new();
        let worded = catalogue
            .format_pattern(pattern, args, &mut errors)
            .into_owned();
        if !errors.is_empty() {
            warn!("{message} in {language:?} is worded with errors: {errors:?}");
        }

        Some(worded)
    })
}

pub fn knows(language: Language, message: &str) -> bool {
    in_the_catalogue_of(language, |catalogue| catalogue.has_message(message))
}

/// Fetches a language's catalogue once, from the folder of the build this tab runs.
/// English is built in and is never fetched.
/// Returns false if the catalogue cannot be fetched; English is then used instead.
pub async fn fetched(language: Language) -> bool {
    if language == Language::English
        || CATALOGUES.with(|catalogues| catalogues[language as usize].get().is_some())
    {
        return true;
    }
    let source = match Request::get(&crate::speech::catalogue::catalogue_at(language.tag()))
        .cache(RequestCache::NoCache)
        .send()
        .await
    {
        Ok(answer) => {
            if answer.ok() {
                answer.text().await.ok()
            } else {
                None
            }
        }
        Err(_) => None,
    };
    let Some(source) = source else {
        warn!("the catalogue of {language:?} could not be fetched");
        return false;
    };
    taken_in(language, source);

    true
}

pub(super) fn taken_in(language: Language, source: String) {
    CATALOGUES.with(|catalogues| {
        _ = catalogues[language as usize].set(catalogue_of(language, source));
    });
}

fn in_the_catalogue_of<T>(
    language: Language,
    read: impl FnOnce(&FluentBundle<FluentResource>) -> T,
) -> T {
    CATALOGUES.with(|catalogues| match catalogues[language as usize].get() {
        Some(catalogue) => read(catalogue),
        None => read(
            catalogues[Language::English as usize]
                .get_or_init(|| catalogue_of(Language::English, ENGLISH.to_owned())),
        ),
    })
}

pub(super) const ENGLISH: &str = include_str!("../../public/catalogue/en.ftl");

fn catalogue_of(language: Language, source: String) -> FluentBundle<FluentResource> {
    let tag: LanguageIdentifier = language.tag().parse().unwrap_or_default();
    let mut catalogue = FluentBundle::new(vec![tag]);
    catalogue.set_use_isolating(false);
    let source = FluentResource::try_new(source).unwrap_or_else(|(partly, _)| partly);
    _ = catalogue.add_resource(source);

    catalogue
}
