use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::Language;

/// Words in every language Weaveling speaks, each language's in a Fluent catalogue of its own.
/// A message a language's catalogue lacks is said in English.
pub struct Catalogue {
    #[cfg(any(test, feature = "testing"))]
    pub(crate) sources: Vec<(Language, &'static str)>,
    bundles: Vec<(Language, FluentBundle<FluentResource>)>,
}

impl Catalogue {
    /// A catalogue of each language's source, as `include_str!` gives it.
    /// A source that cannot be read in full is taken as far as it can be read.
    pub fn of(sources: &[(Language, &'static str)]) -> Self {
        let bundles = sources
            .iter()
            .map(|(language, source)| {
                let tag: LanguageIdentifier = language.tag().parse().unwrap_or_default();
                let mut bundle = FluentBundle::new_concurrent(vec![tag]);
                bundle.set_use_isolating(false);
                let resource = FluentResource::try_new((*source).to_owned())
                    .unwrap_or_else(|(partly, _)| partly);
                let _ = bundle.add_resource(resource);

                (*language, bundle)
            })
            .collect();

        Self {
            #[cfg(any(test, feature = "testing"))]
            sources: sources.to_vec(),
            bundles,
        }
    }

    /// Says a message in a language, with the values it names.
    /// A message the language lacks is said in English, and one nobody has is said as its id.
    pub fn say(&self, language: Language, message: &str, named: &[(&str, &str)]) -> String {
        self.said_in(language, message, named)
            .or_else(|| self.said_in(Language::English, message, named))
            .unwrap_or_else(|| message.to_owned())
    }

    fn said_in(&self, language: Language, message: &str, named: &[(&str, &str)]) -> Option<String> {
        let (_, bundle) = self.bundles.iter().find(|(each, _)| *each == language)?;
        let pattern = bundle.get_message(message)?.value()?;
        let mut args = FluentArgs::new();
        for (name, value) in named {
            args.set(*name, *value);
        }
        let mut errors = Vec::new();
        let said = bundle.format_pattern(pattern, Some(&args), &mut errors);

        errors.is_empty().then(|| said.into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "greeting = Hello { $name }\nfarewell = Goodbye\n";
    const GERMAN: &str = "greeting = Hallo { $name }\n";

    #[test]
    fn a_message_is_said_in_the_language_asked_for_and_in_english_where_it_lacks_one() {
        // given: a catalogue whose German lacks the farewell
        let catalogue = Catalogue::of(&[(Language::English, ENGLISH), (Language::German, GERMAN)]);

        // expect: the greeting is said in German, naming whom, with no marks around the name
        assert_eq!(
            catalogue.say(Language::German, "greeting", &[("name", "Ada")]),
            "Hallo Ada"
        );
        // and: the farewell in English, as German lacks it, as is every message in a language with no catalogue
        assert_eq!(catalogue.say(Language::German, "farewell", &[]), "Goodbye");
        assert_eq!(
            catalogue.say(Language::French, "greeting", &[("name", "Ada")]),
            "Hello Ada"
        );
        // and: a message nobody has is said as its id
        assert_eq!(catalogue.say(Language::English, "nothing", &[]), "nothing");
    }
}
