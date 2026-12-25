use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use invitations_core::{
    DeclineReason, InvitationId, InvitationSummary, InvitationTokenDigest, Outcome, ProjectLink,
    Role, Scope,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemoryInvitationCatalog, Kept};

#[derive(Serialize, Deserialize)]
struct Written {
    id: String,
    version: u64,
    to: String,
    digest: String,
    scope: WrittenScope,
    for_account: Option<String>,
    issued_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    issued_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
    outcome: WrittenOutcome,
    #[serde(with = "time::serde::rfc3339")]
    retire_after: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenScope {
    Instance,
    Project { project: String, role: WrittenRole },
}

#[derive(Serialize, Deserialize)]
enum WrittenRole {
    Owner,
    Author,
    Reader,
}

#[derive(Serialize, Deserialize)]
enum WrittenOutcome {
    Open,
    Accepted,
    Withdrawn,
    DeclinedAddressHasAccount,
    DeclinedTurnedDown,
}

/// Every invitation catalogued, with its address, digest, scope, accounts, moments and outcome.
impl Snapshotted for InMemoryInvitationCatalog {
    fn held(&self) -> Value {
        let written: Vec<Written> = self.read().values().map(Written::from).collect();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut kept = Kept::new();
        for each in written {
            let summary = InvitationSummary::try_from(each)?;
            kept.insert(summary.id, summary);
        }
        *self.write() = kept;

        Ok(())
    }
}

impl From<&InvitationSummary> for Written {
    fn from(summary: &InvitationSummary) -> Self {
        Self {
            id: summary.id.to_string(),
            version: summary.version.count(),
            to: summary.to.as_str().to_owned(),
            digest: summary.digest.as_str().to_owned(),
            scope: WrittenScope::from(&summary.scope),
            for_account: summary.for_account.as_ref().map(AccountId::to_string),
            issued_by: summary.issued_by.as_ref().map(AccountId::to_string),
            issued_at: summary.issued_at,
            until: summary.until,
            outcome: WrittenOutcome::from(summary.outcome),
            retire_after: summary.retire_after,
        }
    }
}

impl TryFrom<Written> for InvitationSummary {
    type Error = Unreadable;

    fn try_from(written: Written) -> Result<Self, Unreadable> {
        let id: InvitationId = written.id.parse().map_err(|invalid| Unreadable {
            why: format!("{:?} is no invitation: {invalid}", written.id),
        })?;
        let to = EmailAddress::new(&written.to).map_err(|invalid| Unreadable {
            why: format!("{:?} is no address: {invalid}", written.to),
        })?;

        Ok(Self {
            id,
            version: Version::of(written.version),
            to,
            digest: InvitationTokenDigest::kept(written.digest),
            scope: Scope::from(written.scope),
            for_account: written.for_account.map(AccountId::from),
            issued_by: written.issued_by.map(AccountId::from),
            issued_at: written.issued_at,
            until: written.until,
            outcome: Outcome::from(written.outcome),
            retire_after: written.retire_after,
        })
    }
}

impl From<&Scope> for WrittenScope {
    fn from(scope: &Scope) -> Self {
        match scope {
            Scope::Instance => Self::Instance,
            Scope::Project { project, role } => Self::Project {
                project: project.to_string(),
                role: match role {
                    Role::Owner => WrittenRole::Owner,
                    Role::Author => WrittenRole::Author,
                    Role::Reader => WrittenRole::Reader,
                },
            },
        }
    }
}

impl From<WrittenScope> for Scope {
    fn from(written: WrittenScope) -> Self {
        match written {
            WrittenScope::Instance => Self::Instance,
            WrittenScope::Project { project, role } => Self::Project {
                project: ProjectLink::from(project),
                role: match role {
                    WrittenRole::Owner => Role::Owner,
                    WrittenRole::Author => Role::Author,
                    WrittenRole::Reader => Role::Reader,
                },
            },
        }
    }
}

impl From<Outcome> for WrittenOutcome {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Open => Self::Open,
            Outcome::Accepted => Self::Accepted,
            Outcome::Withdrawn => Self::Withdrawn,
            Outcome::Declined(DeclineReason::AddressHasAccount) => Self::DeclinedAddressHasAccount,
            Outcome::Declined(DeclineReason::TurnedDown) => Self::DeclinedTurnedDown,
        }
    }
}

impl From<WrittenOutcome> for Outcome {
    fn from(written: WrittenOutcome) -> Self {
        match written {
            WrittenOutcome::Open => Self::Open,
            WrittenOutcome::Accepted => Self::Accepted,
            WrittenOutcome::Withdrawn => Self::Withdrawn,
            WrittenOutcome::DeclinedAddressHasAccount => {
                Self::Declined(DeclineReason::AddressHasAccount)
            }
            WrittenOutcome::DeclinedTurnedDown => Self::Declined(DeclineReason::TurnedDown),
        }
    }
}
