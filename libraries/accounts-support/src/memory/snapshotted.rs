use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use speech::Language;

use super::{InMemoryAccountPeople, Kept, Row};

#[derive(Serialize, Deserialize)]
struct Written {
    account: String,
    name: Option<String>,
    email: Option<String>,
    language: Option<WrittenLanguage>,
}

#[derive(Serialize, Deserialize)]
struct WrittenLanguage {
    tag: String,
    version: u64,
}

/// Every account known, with its name, address and language, the language at the version it was learned at.
impl Snapshotted for InMemoryAccountPeople {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .read()
            .rows
            .iter()
            .map(|(account, row)| Written {
                account: account.as_str().to_owned(),
                name: row.name.clone(),
                email: row.email.as_ref().map(|email| email.as_str().to_owned()),
                language: row.language.map(|(language, version)| WrittenLanguage {
                    tag: language.tag().to_owned(),
                    version: version.count(),
                }),
            })
            .collect();
        written.sort_by(|one, other| one.account.cmp(&other.account));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut kept = Kept::default();
        for each in written {
            let email = each
                .email
                .map(|email| {
                    EmailAddress::new(&email).map_err(|_| Unreadable {
                        why: format!("{email} is not an email address"),
                    })
                })
                .transpose()?;
            let language = each
                .language
                .map(|language| {
                    Language::told(&language.tag)
                        .map(|told| (told, Version::of(language.version)))
                        .ok_or_else(|| Unreadable {
                            why: format!("{} is not a language", language.tag),
                        })
                })
                .transpose()?;
            kept.rows.insert(
                AccountId::from(each.account),
                Row {
                    name: each.name,
                    email,
                    language,
                },
            );
        }
        *self.write() = kept;

        Ok(())
    }
}
