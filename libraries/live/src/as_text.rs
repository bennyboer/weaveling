//! Writes a part of a channel as its text, and reads it back from that text.
//! A teller broadcast to every instance writes its channels down,
//! so a channel naming a project or an account names it with `#[serde(with = "live::as_text")]`.

use std::fmt::Display;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serializer};

pub fn serialize<T: Display, S: Serializer>(part: &T, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(part)
}

pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: TryFrom<String>,
    T::Error: Display,
    D: Deserializer<'de>,
{
    T::try_from(String::deserialize(deserializer)?).map_err(D::Error::custom)
}

#[cfg(test)]
mod tests {
    use std::fmt::{self, Formatter};

    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Debug, PartialEq)]
    struct Even(u32);

    impl TryFrom<String> for Even {
        type Error = String;

        fn try_from(text: String) -> Result<Self, Self::Error> {
            match text.parse::<u32>() {
                Ok(number) if number % 2 == 0 => Ok(Self(number)),
                _ => Err(format!("{text} is no even number")),
            }
        }
    }

    impl Display for Even {
        fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
            write!(f, "{}", self.0)
        }
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Changes(#[serde(with = "crate::as_text")] Even);

    #[test]
    fn a_part_is_written_as_its_text_and_read_back_from_it() {
        // when: a channel is written down
        let written = serde_json::to_string(&Changes(Even(4))).expect("it should be written");

        // then: its part is its text
        assert_eq!(written, r#""4""#);
        // and: it reads back as the same channel
        assert_eq!(
            serde_json::from_str::<Changes>(&written).expect("it should be read"),
            Changes(Even(4))
        );
    }

    #[test]
    fn a_text_its_part_refuses_is_not_read() {
        // when: a text the part refuses is read
        let read = serde_json::from_str::<Changes>(r#""3""#);

        // then: it says why
        assert!(
            read.expect_err("it should be refused")
                .to_string()
                .contains("3 is no even number")
        );
    }
}
