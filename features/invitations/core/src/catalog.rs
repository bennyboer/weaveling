use std::error::Error;

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::{Duration, OffsetDateTime};
use transacting::Transaction;

use crate::id::InvitationId;
use crate::invitation::{DeclineReason, Invitation, Outcome};
use crate::scope::{ProjectLink, Role, Scope};
use crate::token::InvitationTokenDigest;
use email::EmailAddress;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationSummary {
    pub id: InvitationId,
    pub version: Version,
    pub to: EmailAddress,
    pub digest: InvitationTokenDigest,
    pub scope: Scope,
    /// The account it was made for, where the inviter picked it by its name; its address is then never told.
    pub for_account: Option<AccountId>,
    pub issued_by: Option<AccountId>,
    pub issued_at: OffsetDateTime,
    pub until: OffsetDateTime,
    pub outcome: Outcome,
    pub retire_after: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Expired,
    Declined(DeclineReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedInvitation {
    pub summary: InvitationSummary,
    pub status: Status,
    /// The name of the account it was made for, where one was picked; none once that account is deleted.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub account: AccountId,
    pub name: String,
    pub email: EmailAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectName {
    pub project: ProjectLink,
    pub version: Version,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationToYou {
    pub id: InvitationId,
    pub project: ProjectLink,
    pub project_name: Option<String>,
    pub role: Role,
    pub invited_by: Option<String>,
    pub until: OffsetDateTime,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the list of invitations could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The catalog's backend failed, for whatever reason it gives.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// Personal data: in `invitation_summaries`, each invitation's address and issuing account.
/// In `people`, each account's name and email address.
/// In `project_names`, each project's name.
/// `project_trash` and the two tombstone tables keep no personal data.
/// Kept so that invitations can be listed, and show who invited whom into what.
/// Cleaned up: `catalogue-invitation` forgets a summary once the invitation is retired.
/// It lays a tombstone instead, which `forget-old-invitation-tombstones` forgets later.
/// `invitations-forget-deleted-account` forgets a person once the account is deleted.
/// `remember-project-names` forgets a project's name and trash state once it is deleted.
/// It lays a project tombstone, which `forget-old-invitation-tombstones` forgets later.
#[async_trait]
pub trait InvitationCatalog: Send + Sync {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &InvitationSummary,
    ) -> Result<(), CatalogError>;

    async fn listed_after(
        &self,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError>;

    async fn in_project_after(
        &self,
        project: &ProjectLink,
        after: Option<&InvitationId>,
        at_most: usize,
    ) -> Result<Vec<InvitationSummary>, CatalogError>;

    async fn open_to(&self, to: &EmailAddress) -> Result<Vec<InvitationSummary>, CatalogError>;

    async fn open_into(&self, project: &ProjectLink) -> Result<Vec<EmailAddress>, CatalogError>;

    async fn with_digest(
        &self,
        digest: &InvitationTokenDigest,
    ) -> Result<Option<InvitationSummary>, CatalogError>;

    async fn due_for_retiring(
        &self,
        now: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<InvitationId>, CatalogError>;

    async fn forget(
        &self,
        transaction: &mut Transaction,
        invitation: &InvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn forget_invitation_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn remember_person(
        &self,
        transaction: &mut Transaction,
        person: &Person,
    ) -> Result<(), CatalogError>;

    async fn people(&self, accounts: &[AccountId]) -> Result<Vec<Person>, CatalogError>;

    /// Forgets an account's name and email address once the account is deleted.
    async fn forget_person(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), CatalogError>;

    async fn remember_project_name(
        &self,
        transaction: &mut Transaction,
        named: &ProjectName,
    ) -> Result<(), CatalogError>;

    async fn lay_project_tombstone(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn has_project_tombstone(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
    ) -> Result<bool, CatalogError>;

    async fn forget_project_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    async fn project_names(
        &self,
        projects: &[ProjectLink],
    ) -> Result<Vec<ProjectName>, CatalogError>;

    async fn remember_trash(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        version: Version,
        in_the_trash: bool,
    ) -> Result<(), CatalogError>;

    async fn is_in_the_trash(&self, project: &ProjectLink) -> Result<bool, CatalogError>;
}

impl InvitationSummary {
    pub const EXPIRED_LISTED_FOR: Duration = Duration::days(30);
    pub const DECLINED_LISTED_FOR: Duration = Duration::days(30);
    pub const SETTLED_KEPT_FOR: Duration = Duration::days(1);

    pub fn of(id: InvitationId, version: Version, invitation: &Invitation) -> Self {
        Self {
            id,
            version,
            to: invitation.to().clone(),
            digest: invitation.digest().clone(),
            scope: invitation.scope().clone(),
            for_account: invitation.for_account().cloned(),
            issued_by: invitation.issued_by().cloned(),
            issued_at: invitation.issued_at(),
            until: invitation.until(),
            outcome: invitation.outcome(),
            retire_after: retire_after(invitation),
        }
    }

    pub fn status(&self, now: OffsetDateTime) -> Option<Status> {
        match self.outcome {
            Outcome::Declined(reason) => Some(Status::Declined(reason)),
            Outcome::Open => {
                if now > self.until {
                    return Some(Status::Expired);
                }

                Some(Status::Open)
            }
            Outcome::Accepted | Outcome::Withdrawn => None,
        }
    }

    pub fn stays_listed(&self) -> bool {
        matches!(self.outcome, Outcome::Open | Outcome::Declined(_))
    }
}

fn retire_after(invitation: &Invitation) -> OffsetDateTime {
    match (invitation.outcome(), invitation.settled_at()) {
        (Outcome::Declined(_), Some(settled)) => settled + InvitationSummary::DECLINED_LISTED_FOR,
        (Outcome::Accepted | Outcome::Withdrawn, Some(settled)) => {
            (settled + InvitationSummary::SETTLED_KEPT_FOR).max(invitation.until())
        }
        _ => invitation.until() + InvitationSummary::EXPIRED_LISTED_FOR,
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{Agent, Aggregate, AggregateContext, AggregateId, EventMetadata};
    use time::Duration;

    use super::*;
    use crate::invitation::{InvitationEvent, KIND};
    use crate::token::InvitationTokenDigest;

    fn stamped(version: u64, seconds: i64) -> EventMetadata {
        EventMetadata {
            aggregate: AggregateId::from("invitation_1"),
            kind: KIND,
            version: Version::of(version),
            agent: Agent::System,
            occurred_at: clock::at(seconds),
            is_snapshot: false,
            context: AggregateContext::default(),
        }
    }

    fn ada() -> EmailAddress {
        EmailAddress::new("ada@example.com").expect("a plain address")
    }

    #[test]
    fn a_summary_tells_to_whom_by_whom_since_when_until_when_and_how_it_stands() {
        // given: an invitation issued by an account
        let invitation = Invitation::from_first(
            &InvitationEvent::Issued {
                to: ada(),
                digest: InvitationTokenDigest::kept("ab12".to_owned()),
                token: None,
                until: clock::at(5_000),
                scope: Scope::Instance,
                by_an_operator: true,
                for_account: None,
            },
            &EventMetadata {
                agent: Agent::Account(AccountId::from("account_grace")),
                ..stamped(1, 1_000)
            },
        )
        .expect("issuing gives birth");
        let id = InvitationId::generate(clock::at(1_000));

        // then: its summary tells to whom, by whom, since when, until when and that it is open
        assert_eq!(
            InvitationSummary::of(id, Version::of(3), &invitation),
            InvitationSummary {
                id,
                version: Version::of(3),
                to: ada(),
                digest: InvitationTokenDigest::kept("ab12".to_owned()),
                issued_by: Some(AccountId::from("account_grace")),
                issued_at: clock::at(1_000),
                until: clock::at(5_000),
                outcome: Outcome::Open,
                retire_after: clock::at(5_000) + Duration::days(30),
                scope: Scope::Instance,
                for_account: None,
            }
        );

        // when: it is declined
        let mut declined = invitation;
        declined.apply(
            &InvitationEvent::Declined {
                reason: DeclineReason::AddressHasAccount,
            },
            &stamped(2, 1_100),
        );
        // then: its summary tells why
        assert_eq!(
            InvitationSummary::of(id, Version::of(4), &declined).outcome,
            Outcome::Declined(DeclineReason::AddressHasAccount)
        );
    }

    #[test]
    fn only_an_invitation_open_or_declined_stays_on_the_list() {
        // given: a summary for each way an invitation stands
        let summary = |outcome| InvitationSummary {
            id: InvitationId::generate(clock::at(1_000)),
            version: Version::of(1),
            to: ada(),
            digest: InvitationTokenDigest::kept("ab12".to_owned()),
            issued_by: None,
            issued_at: clock::at(1_000),
            until: clock::at(5_000),
            outcome,
            retire_after: clock::at(5_000),
            scope: Scope::Instance,
            for_account: None,
        };

        // then: the open and the declined stay listed
        assert!(summary(Outcome::Open).stays_listed());
        assert!(summary(Outcome::Declined(DeclineReason::AddressHasAccount)).stays_listed());
        // and: the accepted and the withdrawn do not
        assert!(!summary(Outcome::Accepted).stays_listed());
        assert!(!summary(Outcome::Withdrawn).stays_listed());
    }

    #[test]
    fn an_open_invitation_is_listed_open_to_its_last_moment_and_expired_after() {
        // given: the summary of an open invitation
        let summary = InvitationSummary {
            id: InvitationId::generate(clock::at(1_000)),
            version: Version::of(1),
            to: ada(),
            digest: InvitationTokenDigest::kept("ab12".to_owned()),
            issued_by: None,
            issued_at: clock::at(1_000),
            until: clock::at(5_000),
            outcome: Outcome::Open,
            retire_after: clock::at(5_000),
            scope: Scope::Instance,
            for_account: None,
        };

        // then: it is open to its last moment
        assert_eq!(summary.status(clock::at(5_000)), Some(Status::Open));
        // and: expired after
        assert_eq!(summary.status(clock::at(5_001)), Some(Status::Expired));
    }

    #[test]
    fn a_declined_invitation_is_listed_declined_whenever_and_the_settled_not_at_all() {
        // given: summaries of a declined, an accepted and a withdrawn invitation
        let summary = |outcome| InvitationSummary {
            id: InvitationId::generate(clock::at(1_000)),
            version: Version::of(1),
            to: ada(),
            digest: InvitationTokenDigest::kept("ab12".to_owned()),
            issued_by: None,
            issued_at: clock::at(1_000),
            until: clock::at(5_000),
            outcome,
            retire_after: clock::at(5_000),
            scope: Scope::Instance,
            for_account: None,
        };
        let declined = Outcome::Declined(DeclineReason::AddressHasAccount);

        // then: before and after its last moment the declined is listed declined and the settled not at all
        for now in [clock::at(2_000), clock::at(9_000)] {
            assert_eq!(
                summary(declined).status(now),
                Some(Status::Declined(DeclineReason::AddressHasAccount)),
                "why it was declined tells more than that it ran out"
            );
            assert_eq!(summary(Outcome::Accepted).status(now), None);
            assert_eq!(summary(Outcome::Withdrawn).status(now), None);
        }
    }

    #[test]
    fn an_invitation_retires_a_month_after_running_out_or_being_declined_and_a_day_after_settling_but_never_before_running_out()
     {
        // given: an issued invitation
        let issued = || {
            Invitation::from_first(
                &InvitationEvent::Issued {
                    to: ada(),
                    digest: InvitationTokenDigest::kept("ab12".to_owned()),
                    token: None,
                    until: clock::at(5_000),
                    scope: Scope::Instance,
                    by_an_operator: true,
                    for_account: None,
                },
                &stamped(1, 1_000),
            )
            .expect("issuing gives birth")
        };
        // and: one settled
        let settled = |event: InvitationEvent| {
            let mut invitation = issued();
            invitation.apply(&event, &stamped(2, 2_000));
            InvitationSummary::of(
                InvitationId::generate(clock::at(1_000)),
                Version::of(2),
                &invitation,
            )
            .retire_after
        };

        // then: one left open retires a month after running out
        assert_eq!(
            InvitationSummary::of(
                InvitationId::generate(clock::at(1_000)),
                Version::of(1),
                &issued()
            )
            .retire_after,
            clock::at(5_000) + Duration::days(30),
            "an operator sees for a month that an invitation ran out"
        );
        // and: one declined, a month after its declining
        assert_eq!(
            settled(InvitationEvent::Declined {
                reason: DeclineReason::AddressHasAccount
            }),
            clock::at(2_000) + Duration::days(30),
            "and for a month why one was declined"
        );
        // and: one taken up or withdrawn, a day after but never before it runs out
        for gone in [
            InvitationEvent::Accepted {
                scope: Scope::Instance,
            },
            InvitationEvent::Withdrawn,
        ] {
            let mut holding_long = Invitation::from_first(
                &InvitationEvent::Issued {
                    to: ada(),
                    digest: InvitationTokenDigest::kept("ab12".to_owned()),
                    token: None,
                    until: clock::at(500_000),
                    scope: Scope::Instance,
                    by_an_operator: true,
                    for_account: None,
                },
                &stamped(1, 1_000),
            )
            .expect("issuing gives birth");
            holding_long.apply(&gone, &stamped(2, 2_000));
            assert_eq!(
                InvitationSummary::of(
                    InvitationId::generate(clock::at(1_000)),
                    Version::of(2),
                    &holding_long
                )
                .retire_after,
                clock::at(500_000),
                "never before it runs out, or a late issue could open a withdrawn link again"
            );
            assert_eq!(settled(gone), clock::at(2_000) + Duration::days(1));
        }
        // and: one withdrawn after running out, a day after
        let mut long_after = issued();
        long_after.apply(&InvitationEvent::Withdrawn, &stamped(2, 9_000));
        assert_eq!(
            InvitationSummary::of(
                InvitationId::generate(clock::at(1_000)),
                Version::of(2),
                &long_after
            )
            .retire_after,
            clock::at(9_000) + Duration::days(1),
            "withdrawn after it ran out, a day after"
        )
    }
}
