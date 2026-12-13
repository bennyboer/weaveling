/// A language Weaveling speaks, the same ones the client speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord, Default)]
pub enum Language {
    #[default]
    English,
    German,
    Spanish,
    French,
    Portuguese,
}

impl Language {
    pub const EVERY: [Self; 5] = [
        Self::English,
        Self::German,
        Self::Spanish,
        Self::French,
        Self::Portuguese,
    ];

    /// The language's tag, as the client and the catalogues name it.
    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::Portuguese => "pt-BR",
        }
    }

    /// The language a tag names, by its first part, so `de-AT` is German.
    /// None where Weaveling does not speak it.
    pub fn told(tag: &str) -> Option<Self> {
        let primary = tag.split('-').next()?.to_ascii_lowercase();

        Self::EVERY
            .into_iter()
            .find(|language| language.tag().split('-').next() == Some(primary.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_told_by_its_tag_or_by_its_first_part() {
        // expect: each language is told by its own tag
        for language in Language::EVERY {
            assert_eq!(Language::told(language.tag()), Some(language));
        }
        // and: by the first part of a tag, whatever its case
        assert_eq!(Language::told("de-AT"), Some(Language::German));
        assert_eq!(Language::told("PT"), Some(Language::Portuguese));
        // and: a language Weaveling does not speak is none
        assert_eq!(Language::told("nl"), None);
        assert_eq!(Language::told(""), None);
    }
}
