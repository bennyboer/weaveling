use thiserror::Error;

/// The name a guest gives, which the authors see with what they say: never blank, on one line, and short.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestName(String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum InvalidGuestName {
    #[error("a guest gives a name")]
    Blank,
    #[error("a guest's name is at most {max} characters, got {actual}")]
    TooLong { max: usize, actual: usize },
    #[error("a guest's name holds no control characters")]
    ControlCharacter,
}

impl GuestName {
    pub const MAX_CHARS: usize = 80;

    pub fn new(raw: &str) -> Result<Self, InvalidGuestName> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(InvalidGuestName::Blank);
        }
        if trimmed.chars().any(char::is_control) {
            return Err(InvalidGuestName::ControlCharacter);
        }
        let actual = trimmed.chars().count();
        if actual > Self::MAX_CHARS {
            return Err(InvalidGuestName::TooLong {
                max: Self::MAX_CHARS,
                actual,
            });
        }

        Ok(Self(trimmed.to_owned()))
    }

    pub fn kept(name: String) -> Self {
        Self(name)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_guest_says_something_on_one_short_line() {
        // expect: trimmed
        assert_eq!(
            GuestName::new("  Priya ").map(|name| name.as_str().to_owned()),
            Ok("Priya".to_owned())
        );
        // and: refused when blank, broken or too long
        assert_eq!(GuestName::new(" "), Err(InvalidGuestName::Blank));
        assert_eq!(
            GuestName::new("Pri\nya"),
            Err(InvalidGuestName::ControlCharacter)
        );
        assert!(matches!(
            GuestName::new(&"a".repeat(GuestName::MAX_CHARS + 1)),
            Err(InvalidGuestName::TooLong { .. })
        ));
    }
}
