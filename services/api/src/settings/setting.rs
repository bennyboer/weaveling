use std::fmt::{self, Debug, Display, Formatter};
use std::path::{Path, PathBuf};
use std::{env, fs};

use super::Unsettled;

/// A setting's value and its source: an environment variable or a key in the settings file.
/// So when a value cannot be read, the error says where to fix it.
#[derive(Clone, PartialEq, Eq)]
pub struct Setting {
    pub value: String,
    pub source: String,
    secret: bool,
}

impl Setting {
    pub fn new(source: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            source: source.into(),
            secret: false,
        }
    }

    /// A setting whose value is never shown, in a refusal or a log.
    pub fn secret(source: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            secret: true,
            ..Self::new(source, value)
        }
    }

    fn shown(&self) -> &str {
        if self.secret { "…" } else { &self.value }
    }
}

/// A secret, given either directly or as the path of a file that holds it.
/// This way the secret need not be put in a variable or in the settings file.
/// A path starting with `~/` lies in the home folder of whoever runs the server.
pub(super) fn secret(
    given: Option<Setting>,
    in_file: Option<Setting>,
) -> Result<Option<Setting>, Unsettled> {
    match (given, in_file) {
        (Some(given), Some(in_file)) => Err(Unsettled::Doubled(given.source, in_file.source)),
        (Some(given), None) => Ok(Some(Setting::secret(given.source, given.value))),
        (None, Some(in_file)) => {
            let path = crate::settings::setting::at_home(in_file.value.trim(), env::home_dir());
            let read = fs::read_to_string(&path).map_err(|why| {
                Unsettled::SecretFile(in_file.source.clone(), path.clone(), why.to_string())
            })?;

            Ok(Some(Setting::secret(
                format!("the file {} named by {}", path.display(), in_file.source),
                read.trim(),
            )))
        }
        (None, None) => Ok(None),
    }
}

/// The path as written, a leading `~/` or `~\` standing for the home folder, where there is one.
fn at_home(path: &str, home: Option<PathBuf>) -> PathBuf {
    match (
        path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")),
        home,
    ) {
        (Some(within), Some(home)) => home.join(within),
        _ => Path::new(path).to_owned(),
    }
}

impl Display for Setting {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} is '{}'", self.source, self.shown())
    }
}

impl Debug for Setting {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Setting")
            .field("value", &self.shown())
            .field("source", &self.source)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_starting_with_a_tilde_lies_in_the_home_folder() {
        // given: a home folder
        let home = Some(PathBuf::from("/home/ada"));

        // expect: a path starting with ~ and a slash of either kind lies within it
        assert_eq!(
            at_home("~/.weaveling/resend.key", home.clone()),
            PathBuf::from("/home/ada").join(".weaveling/resend.key")
        );
        assert_eq!(
            at_home(r"~\.weaveling\resend.key", home.clone()),
            PathBuf::from("/home/ada").join(r".weaveling\resend.key")
        );
        // and: any other path is taken as written
        for written in ["/etc/weaveling/smtp", "~ada/smtp", "smtp~/key"] {
            assert_eq!(at_home(written, home.clone()), PathBuf::from(written));
        }
        // and: without a home folder, so is one starting with a tilde
        assert_eq!(
            at_home("~/.weaveling/resend.key", None),
            PathBuf::from("~/.weaveling/resend.key")
        );
    }
}
