use std::collections::HashMap;

use guests_core::{GuestId, GuestSession, GuestSessionDigest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::InMemoryGuestSessions;

#[derive(Serialize, Deserialize)]
struct Written {
    digest: String,
    guest: String,
    #[serde(with = "time::serde::rfc3339")]
    begun: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
}

/// Every guest's session by the digest of its token, with when it began and when it runs out.
impl Snapshotted for InMemoryGuestSessions {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .iter()
            .map(|(digest, session)| Written {
                digest: digest.as_str().to_owned(),
                guest: session.guest.to_string(),
                begun: session.begun,
                until: session.until,
            })
            .collect();
        written.sort_by(|one, other| one.digest.cmp(&other.digest));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut sessions = HashMap::new();
        for each in written {
            sessions.insert(
                GuestSessionDigest::kept(each.digest),
                GuestSession {
                    guest: crate::written::id::<GuestId>(&each.guest)?,
                    begun: each.begun,
                    until: each.until,
                },
            );
        }
        *self.kept() = sessions;

        Ok(())
    }
}
