use std::collections::{BTreeMap, BTreeSet};

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser;

use crate::{Catalogue, Language};

impl Catalogue {
    /// Where a language says something other than English does: a language with no catalogue,
    /// a catalogue that cannot be read, a message it lacks or has beyond English, or one naming other values.
    /// Empty where every language says what English says.
    pub fn unalike(&self) -> Vec<String> {
        let Some(english) = self.messages_of(Language::English) else {
            return vec!["English has no catalogue, or it cannot be read".to_owned()];
        };
        let mut unalike = Vec::new();
        for language in Language::EVERY
            .into_iter()
            .filter(|language| *language != Language::English)
        {
            let Some(messages) = self.messages_of(language) else {
                unalike.push(format!(
                    "{} has no catalogue, or it cannot be read",
                    language.tag()
                ));
                continue;
            };
            for (message, named) in &english {
                match messages.get(message) {
                    None => unalike.push(format!("{} lacks {message}", language.tag())),
                    Some(theirs) if theirs != named => unalike.push(format!(
                        "{} names other values in {message}",
                        language.tag()
                    )),
                    Some(_) => {}
                }
            }
            for message in messages
                .keys()
                .filter(|message| !english.contains_key(*message))
            {
                unalike.push(format!(
                    "{} has {message}, which English has not",
                    language.tag()
                ));
            }
        }

        unalike
    }

    fn messages_of(&self, language: Language) -> Option<BTreeMap<String, BTreeSet<String>>> {
        let (_, source) = self.sources.iter().find(|(each, _)| *each == language)?;
        let resource = parser::parse(*source).ok()?;

        Some(
            resource
                .body
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Message(message) => {
                        let mut named = BTreeSet::new();
                        if let Some(pattern) = &message.value {
                            crate::alike::named_in(pattern, &mut named);
                        }
                        Some((message.id.name.to_owned(), named))
                    }
                    _ => None,
                })
                .collect(),
        )
    }
}

fn named_in(pattern: &Pattern<&str>, named: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let PatternElement::Placeable { expression } = element {
            crate::alike::named_in_expression(expression, named);
        }
    }
}

fn named_in_expression(expression: &Expression<&str>, named: &mut BTreeSet<String>) {
    match expression {
        Expression::Inline(inline) => crate::alike::named_in_inline(inline, named),
        Expression::Select { selector, variants } => {
            crate::alike::named_in_inline(selector, named);
            for variant in variants {
                crate::alike::named_in(&variant.value, named);
            }
        }
    }
}

fn named_in_inline(inline: &InlineExpression<&str>, named: &mut BTreeSet<String>) {
    match inline {
        InlineExpression::VariableReference { id } => {
            named.insert(id.name.to_owned());
        }
        InlineExpression::Placeable { expression } => {
            crate::alike::named_in_expression(expression, named);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGLISH: &str = "greeting = Hello { $name }\nfarewell = Goodbye\n";

    #[test]
    fn what_a_language_says_other_than_english_is_told() {
        // given: a catalogue whose German lacks one message, names other values in one, and has one of its own,
        // and with no catalogue for the other languages
        let catalogue = Catalogue::of(&[
            (Language::English, ENGLISH),
            (
                Language::German,
                "greeting = Hallo { $whom }\nextra = Mehr\n",
            ),
        ]);

        // when: what is unalike is asked
        let unalike = catalogue.unalike();

        // then: each difference is told
        assert_eq!(
            unalike,
            [
                "de lacks farewell",
                "de names other values in greeting",
                "de has extra, which English has not",
                "es has no catalogue, or it cannot be read",
                "fr has no catalogue, or it cannot be read",
                "pt-BR has no catalogue, or it cannot be read",
            ]
        );
    }
}
