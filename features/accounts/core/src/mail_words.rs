use std::sync::LazyLock;

use speech::{Catalogue, Language};

/// The words of the mails accounts send, in every language.
pub(crate) static MAIL_WORDS: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::of(&[
        (Language::English, include_str!("../mail/en.ftl")),
        (Language::German, include_str!("../mail/de.ftl")),
        (Language::Spanish, include_str!("../mail/es.ftl")),
        (Language::French, include_str!("../mail/fr.ftl")),
        (Language::Portuguese, include_str!("../mail/pt-BR.ftl")),
    ])
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_says_what_english_says_in_the_mails() {
        // expect: the mails' words are alike in every language
        assert_eq!(MAIL_WORDS.unalike(), Vec::<String>::new());
    }
}
