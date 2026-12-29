use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent};
use speech::Language;
use time::{Duration, OffsetDateTime};
use transactions::Transaction;

use crate::catalog::CatalogError;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::secrets::PasswordDigest;
use crate::subject::Subject;

mod id {
    ids::id!(PendingInvitationId, "pending_invitation_");
}

pub use id::PendingInvitationId;

/// How long people invited to a subject not heard of yet wait for it, before they are dropped.
pub const PENDING_KEPT_FOR: Duration = Duration::hours(1);

/// People invited to a subject the guests feature has not heard of yet, as asked:
/// whom, by their addresses and the known guests picked, with the password and the language asked,
/// by which account and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingInvitation {
    pub id: PendingInvitationId,
    pub subject: Subject,
    pub asked_by: AccountId,
    pub emails: Vec<EmailAddress>,
    pub known: Vec<String>,
    pub password: Option<PasswordDigest>,
    pub language: Language,
    pub asked_at: OffsetDateTime,
}

/// Personal data: the addresses invited, the ids of the known guests picked, the account that invited them,
/// and the digest of the password asked.
/// `pending_guest_invitations` keeps each invitation asked for a subject not heard of yet, by its id.
/// Kept so that people invited to a copy made a moment ago are invited once the guests feature hears of it.
/// Cleaned up: an invitation goes once it is sent, or refused as its subject is heard of;
/// `drop-pending-guest-invitations` drops one whose subject is not heard of within `PENDING_KEPT_FOR`.
#[async_trait]
pub trait PendingGuestInvitations: Send + Sync {
    async fn keep(
        &self,
        transaction: &mut Transaction,
        pending: &PendingInvitation,
    ) -> Result<(), CatalogError>;

    /// The invitations waiting for the subject, the oldest first.
    async fn pending_on(&self, subject: &Subject) -> Result<Vec<PendingInvitation>, CatalogError>;

    /// Lets go of the invitation, and answers whether it was still kept.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &PendingInvitationId,
    ) -> Result<bool, CatalogError>;

    /// Forgets at most `at_most` invitations asked before the moment given, the oldest first,
    /// and answers how many it forgot.
    async fn forget_asked_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}

/// People invited to a subject, as asked: by their addresses and the known guests picked,
/// every link asking the password digested, if one is given, in the language given.
#[derive(Debug, Clone)]
pub(crate) struct Invitees {
    pub(crate) emails: Vec<EmailAddress>,
    pub(crate) known: Vec<String>,
    pub(crate) password: Option<PasswordDigest>,
    pub(crate) language: Language,
}

impl GuestsCore {
    /// Keeps people invited by an account to a subject not heard of yet, to be invited once it is.
    /// The subject may have been heard of in the meantime, so they are invited at once if it was.
    pub(crate) async fn invite_once_heard_of(
        &self,
        subject: &Subject,
        invitees: Invitees,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let Agent::Account(account) = agent else {
            return Err(GuestsError::SubjectNotThere);
        };
        let pending = PendingInvitation {
            id: PendingInvitationId::generate(self.clock.now()),
            subject: subject.clone(),
            asked_by: account.clone(),
            emails: invitees.emails,
            known: invitees.known,
            password: invitees.password,
            language: invitees.language,
            asked_at: self.clock.now(),
        };
        transactions::retrying!(&*self.transactions, |transaction| {
            self.pending.keep(transaction, &pending).await?;

            Ok::<_, GuestsError>(())
        })?;

        self.send_pending_invitations_on(subject).await
    }

    /// Invites the people waiting for the subject, once it is heard of, each as the account that asked.
    /// Whoever may not invite them now, or whom they may not be invited as, is told nothing; the invitation is dropped.
    /// Each goes out once, however often this is asked.
    pub async fn send_pending_invitations_on(&self, subject: &Subject) -> Result<(), GuestsError> {
        if self.reading_copies.known(subject).await?.is_none() {
            return Ok(());
        }
        for pending in self.pending.pending_on(subject).await? {
            let agent = Agent::Account(pending.asked_by.clone());
            let invitees = Invitees {
                emails: pending.emails.clone(),
                known: pending.known.clone(),
                password: pending.password.clone(),
                language: pending.language,
            };
            match self
                .invite(subject, &invitees, &agent, Some(&pending.id))
                .await
            {
                Ok(_) => {}
                Err(refused) => {
                    if crate::pending::is_failure(&refused) {
                        return Err(refused);
                    }
                    tracing::info!(%refused, "people invited to a subject not heard of yet were not invited");
                    transactions::retrying!(&*self.transactions, |transaction| {
                        self.pending.forget(transaction, &pending.id).await?;

                        Ok::<_, GuestsError>(())
                    })?;
                }
            }
        }

        Ok(())
    }

    /// Drops, in batches, the people invited to a subject not heard of within `PENDING_KEPT_FOR`,
    /// and answers how many invitations it dropped.
    pub async fn drop_pending_invitations(&self, at_most: u64) -> Result<u64, GuestsError> {
        let before = self.clock.now() - PENDING_KEPT_FOR;

        transactions::retrying!(&*self.transactions, |transaction| {
            Ok::<_, GuestsError>(
                self.pending
                    .forget_asked_before(transaction, before, at_most)
                    .await?,
            )
        })
    }
}

/// Whether the error is a failure to reach what the guests keep, rather than a refusal of the invitation.
fn is_failure(error: &GuestsError) -> bool {
    matches!(
        error,
        GuestsError::Throttles(_)
            | GuestsError::Authorizer(_)
            | GuestsError::Access(_)
            | GuestsError::AccountNames(_)
            | GuestsError::Catalog(_)
            | GuestsError::Transaction(_)
            | GuestsError::Events(_)
            | GuestsError::GuestEvents(_)
            | GuestsError::KnownProjectGuestEvents(_)
    )
}
