use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;

use crate::{Mail, Mailer, Unsent};

/// Personal data: each mail it is given, with its address, subject and body.
/// A body can hold a name, a code or a link.
/// It writes every mail as a file into a folder.
/// Kept so that whoever reads the folder can pass the mail on, or read it while developing.
/// Cleaned up: by whoever runs the instance, as the folder is theirs.
/// Weaveling never deletes a file from the folder.
pub struct DroppingMailer {
    into: PathBuf,
    dropped: AtomicU64,
}

impl DroppingMailer {
    pub fn into(directory: impl Into<PathBuf>) -> Self {
        Self {
            into: directory.into(),
            dropped: AtomicU64::new(0),
        }
    }

    fn named(&self) -> String {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_nanos())
            .unwrap_or_default();
        let dropped = self.dropped.fetch_add(1, Ordering::Relaxed);

        format!("{since:020}-{dropped:06}.json")
    }
}

#[async_trait]
impl Mailer for DroppingMailer {
    async fn send(&self, mail: Mail) -> Result<(), Unsent> {
        let unsent = |because: String| Unsent {
            to: mail.to.clone(),
            because,
        };
        let writing = self.into.with_extension("writing");
        fs::create_dir_all(&self.into).map_err(|why| unsent(why.to_string()))?;
        fs::create_dir_all(&writing).map_err(|why| unsent(why.to_string()))?;
        let written =
            serde_json::to_vec_pretty(&mail).expect("a mail is plain text and serializes");
        let named = self.named();
        fs::write(writing.join(&named), written).map_err(|why| unsent(why.to_string()))?;
        fs::rename(writing.join(&named), self.into.join(&named))
            .map_err(|why| unsent(why.to_string()))?;
        tracing::info!(to = %mail.to, subject = %mail.subject, "[mail] dropped as {named}");

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_drop(called: &str) -> PathBuf {
        let drop = std::env::temp_dir().join(format!(
            "weaveling-mail-drop-{called}-{}",
            std::process::id()
        ));
        let _gone = fs::remove_dir_all(&drop);

        drop
    }

    fn a_mail(to: &str, body: &str) -> Mail {
        Mail {
            to: to.to_owned(),
            subject: "Your Weaveling code".to_owned(),
            html: String::new(),
            body: body.to_owned(),
            unsubscribe_link: None,
            caused_by: None,
        }
    }

    fn dropped(drop: &PathBuf) -> Vec<Mail> {
        let mut names: Vec<_> = fs::read_dir(drop)
            .expect("the drop should exist")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        names.sort();

        names
            .iter()
            .map(|path| {
                let read: serde_json::Value =
                    serde_json::from_slice(&fs::read(path).expect("readable"))
                        .expect("a mail as JSON");
                a_mail(
                    read["to"].as_str().expect("to"),
                    read["body"].as_str().expect("body"),
                )
            })
            .collect()
    }

    #[tokio::test]
    async fn each_mail_is_dropped_as_a_file_of_its_own_in_the_order_sent() {
        // given: a mailer dropping into an empty place
        let drop = a_drop("order");
        let mailer = DroppingMailer::into(&drop);

        // when: three mails are sent
        for body in ["first", "second", "third"] {
            mailer
                .send(a_mail("ada@example.com", body))
                .await
                .expect("dropping should succeed");
        }

        // then: each lies in a file of its own in the order sent
        assert_eq!(
            dropped(&drop),
            vec![
                a_mail("ada@example.com", "first"),
                a_mail("ada@example.com", "second"),
                a_mail("ada@example.com", "third"),
            ],
            "whoever reads the drop takes the newest mail for an address, so the names must sort as sent"
        );
        let _gone = fs::remove_dir_all(&drop);
    }

    #[tokio::test]
    async fn a_drop_not_there_yet_is_made() {
        // given: a drop not there yet
        let drop = a_drop("made").join("deeper");

        // when: a mail is sent into it
        DroppingMailer::into(&drop)
            .send(a_mail("ada@example.com", "123456"))
            .await
            .expect("dropping should succeed");

        // then: the drop holds it
        assert_eq!(dropped(&drop).len(), 1);
        let _gone = fs::remove_dir_all(drop.parent().expect("a parent"));
    }
}
