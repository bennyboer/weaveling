#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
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

    pub fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
            Self::Spanish => "es",
            Self::French => "fr",
            Self::Portuguese => "pt-BR",
        }
    }

    pub fn own_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::German => "Deutsch",
            Self::Spanish => "Español",
            Self::French => "Français",
            Self::Portuguese => "Português do Brasil",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::English => "EN",
            Self::German => "DE",
            Self::Spanish => "ES",
            Self::French => "FR",
            Self::Portuguese => "PT",
        }
    }

    pub fn machine_translated(self) -> bool {
        matches!(self, Self::Spanish | Self::French | Self::Portuguese)
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split('-').next()?.to_ascii_lowercase();

        Self::EVERY
            .into_iter()
            .find(|language| language.tag().split('-').next() == Some(primary.as_str()))
    }
}

pub fn the_reader_s() -> Language {
    leptos::prelude::window()
        .navigator()
        .languages()
        .iter()
        .filter_map(|tag| tag.as_string())
        .find_map(|tag| Language::from_tag(&tag))
        .unwrap_or(Language::English)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_is_told_by_its_language_whatever_its_region() {
        // expect: each tag the app speaks is its language, with or without a region, in any case
        assert_eq!(Language::from_tag("de-AT"), Some(Language::German));
        assert_eq!(Language::from_tag("pt-PT"), Some(Language::Portuguese));
        assert_eq!(Language::from_tag("pt-BR"), Some(Language::Portuguese));
        assert_eq!(Language::from_tag("EN"), Some(Language::English));
        assert_eq!(Language::from_tag("fr"), Some(Language::French));
        assert_eq!(Language::from_tag("es-MX"), Some(Language::Spanish));
    }

    #[test]
    fn a_language_the_app_does_not_speak_is_told_by_none() {
        // expect: no language for a tag the app does not speak or for none
        assert_eq!(Language::from_tag("it"), None);
        assert_eq!(Language::from_tag(""), None);
    }
}
