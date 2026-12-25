use eventsourcing::AccountId;
use guests_core::{PasswordDigest, PendingInvitation, PendingInvitationId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use speech::Language;
use time::OffsetDateTime;

use super::InMemoryPendingGuestInvitations;
use crate::written::WrittenSubject;

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    subject: WrittenSubject,
    asked_by: String,
    emails: Vec<String>,
    known: Vec<String>,
    password: Option<String>,
    language: String,
    #[serde(with = "time::serde::rfc3339")]
    asked_at: OffsetDateTime,
}

/// Every invitation waiting for its subject, in the order they were kept: whom, by whom, when,
/// with the password digest and the language asked.
impl Snapshotted for InMemoryPendingGuestInvitations {
    fn held(&self) -> Value {
        let written: Vec<Written> = self
            .kept
            .read()
            .expect("pending invitations lock poisoned")
            .iter()
            .map(|pending| Written {
                id: pending.id.to_string(),
                subject: WrittenSubject::from(&pending.subject),
                asked_by: pending.asked_by.as_str().to_owned(),
                emails: pending
                    .emails
                    .iter()
                    .map(|email| email.as_str().to_owned())
                    .collect(),
                known: pending.known.clone(),
                password: pending
                    .password
                    .as_ref()
                    .map(|password| password.as_str().to_owned()),
                language: pending.language.tag().to_owned(),
                asked_at: pending.asked_at,
            })
            .collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut kept = Vec::with_capacity(written.len());
        for each in written {
            kept.push(PendingInvitation {
                id: crate::written::id::<PendingInvitationId>(&each.id)?,
                subject: each.subject.into(),
                asked_by: AccountId::from(each.asked_by),
                emails: each
                    .emails
                    .iter()
                    .map(|email| crate::written::address(email))
                    .collect::<Result<_, _>>()?,
                known: each.known,
                password: each.password.map(PasswordDigest::kept),
                language: Language::told(&each.language).ok_or_else(|| Unreadable {
                    why: format!("{:?} is no language spoken", each.language),
                })?,
                asked_at: each.asked_at,
            });
        }
        *self
            .kept
            .write()
            .expect("pending invitations lock poisoned") = kept;

        Ok(())
    }
}
