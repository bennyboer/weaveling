use eventsourcing::{Agent, AggregateId, Version};
use time::OffsetDateTime;
use transactions::Transaction;

use super::AccountsCore;
use crate::account::AccountCommand;
use crate::decline::DeclineReason;
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::session::TokenDigest;
use crate::ticket::{InvitationScope, InvitationTicket, InvitationToken};

impl AccountsCore {
    pub async fn take_up_invitation(
        &self,
        id: &AccountId,
        token: &str,
    ) -> Result<InvitationTicket, AccountsError> {
        let digest = InvitationToken::presented(token).digest();
        let found = self.found_ticket(id, &digest).await?;

        self.take_up(id, &digest, &found).await
    }

    pub async fn take_up_invitation_by_id(
        &self,
        id: &AccountId,
        invitation: &str,
    ) -> Result<InvitationTicket, AccountsError> {
        let (digest, found) = self.found_ticket_by_id(id, invitation).await?;

        self.take_up(id, &digest, &found).await
    }

    /// Turns down the invitation the token is for, and tells what it was into,
    /// so whoever turned it down may also block its project from inviting them again.
    pub async fn decline_invitation(
        &self,
        id: &AccountId,
        token: &str,
    ) -> Result<InvitationScope, AccountsError> {
        let digest = InvitationToken::presented(token).digest();
        let found = self.found_ticket(id, &digest).await?;
        self.turn_down(id, &digest).await?;

        Ok(found.scope)
    }

    pub async fn decline_invitation_by_id(
        &self,
        id: &AccountId,
        invitation: &str,
    ) -> Result<(), AccountsError> {
        let (digest, _found) = self.found_ticket_by_id(id, invitation).await?;

        self.turn_down(id, &digest).await
    }

    async fn found_ticket_by_id(
        &self,
        id: &AccountId,
        invitation: &str,
    ) -> Result<(TokenDigest, InvitationTicket), AccountsError> {
        let Some(digest) = self.invitation_tickets.digest_of_ticket(invitation).await? else {
            return Err(AccountsError::InvitationInvalid);
        };

        match self.found_ticket(id, &digest).await {
            Ok(found) => Ok((digest, found)),
            Err(AccountsError::InvitationForAnotherAddress) => {
                Err(AccountsError::InvitationInvalid)
            }
            Err(refused) => Err(refused),
        }
    }

    async fn found_ticket(
        &self,
        id: &AccountId,
        digest: &TokenDigest,
    ) -> Result<InvitationTicket, AccountsError> {
        let Some(found) = self.invitation_tickets.find_ticket(digest).await? else {
            return Err(AccountsError::InvitationInvalid);
        };
        self.assert_not_expired(&found)?;
        if found.to != *self.get(None, id).await?.state.email() {
            return Err(AccountsError::InvitationForAnotherAddress);
        }

        Ok(found)
    }

    /// Takes the invitation ticket a token stands for, so that it is used only once.
    pub(super) async fn take_invitation_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<InvitationTicket, AccountsError> {
        self.invitation_tickets
            .take_ticket(transaction, digest)
            .await?
            .ok_or(AccountsError::InvitationInvalid)
    }

    async fn take_up(
        &self,
        id: &AccountId,
        digest: &TokenDigest,
        found: &InvitationTicket,
    ) -> Result<InvitationTicket, AccountsError> {
        self.assert_into_a_project(&found.scope)?;
        transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_takes_invitations(transaction, &found.scope)
                .await?;
            let ticket = self.take_invitation_ticket(transaction, digest).await?;
            self.events
                .execute(
                    transaction,
                    &AggregateId::from(id),
                    AccountCommand::TakeUpInvitation {
                        invitation: ticket.invitation.clone(),
                    },
                    &id.acting(),
                )
                .await?;
            Ok(ticket)
        })
    }

    async fn turn_down(&self, id: &AccountId, digest: &TokenDigest) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let ticket = self.take_invitation_ticket(transaction, digest).await?;
            self.events
                .execute(
                    transaction,
                    &AggregateId::from(id),
                    AccountCommand::DeclineInvitation {
                        invitation: ticket.invitation,
                        reason: DeclineReason::TurnedDown,
                    },
                    &id.acting(),
                )
                .await?;
            Ok(())
        })
    }

    pub async fn keep_invitation_ticket(
        &self,
        within: Option<&mut Transaction>,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let fresh = self
                .invitation_tickets
                .keep_ticket(transaction, digest, ticket)
                .await?;
            if fresh && ticket.scope == InvitationScope::Instance {
                self.decline_for_an_account(transaction, ticket).await?;
            }

            Ok(())
        })
    }

    async fn decline_for_an_account(
        &self,
        transaction: &mut Transaction,
        ticket: &InvitationTicket,
    ) -> Result<(), AccountsError> {
        let Some((id, _)) = self.whose(Some(&mut *transaction), &ticket.to).await? else {
            return Ok(());
        };

        self.invitation_tickets
            .forget_ticket(transaction, &ticket.invitation)
            .await?;
        self.events
            .execute(
                transaction,
                &AggregateId::from(&id),
                AccountCommand::DeclineInvitation {
                    invitation: ticket.invitation.clone(),
                    reason: DeclineReason::AddressHasAccount,
                },
                &Agent::System,
            )
            .await?;

        Ok(())
    }

    /// Refuses an invitation that ran out.
    pub(super) fn assert_not_expired(
        &self,
        ticket: &InvitationTicket,
    ) -> Result<(), AccountsError> {
        if self.clock.now() > ticket.until {
            return Err(AccountsError::InvitationExpired);
        }

        Ok(())
    }

    /// Refuses an invitation into the instance, as only signing up takes one up.
    fn assert_into_a_project(&self, scope: &InvitationScope) -> Result<(), AccountsError> {
        if *scope == InvitationScope::Instance {
            return Err(AccountsError::InvitationInvalid);
        }

        Ok(())
    }

    /// Refuses an invitation into a project that was deleted, as invalid,
    /// and into one that lies in the trash, as paused.
    pub(super) async fn assert_project_takes_invitations(
        &self,
        transaction: &mut Transaction,
        scope: &InvitationScope,
    ) -> Result<(), AccountsError> {
        let InvitationScope::Project { project } = scope else {
            return Ok(());
        };
        if self
            .projects
            .kept
            .is_deleted(Some(&mut *transaction), project)
            .await?
        {
            return Err(AccountsError::InvitationInvalid);
        }
        if self
            .projects
            .trash
            .is_in_the_trash(Some(transaction), project)
            .await?
        {
            return Err(AccountsError::InvitationPaused);
        }

        Ok(())
    }

    pub async fn remember_trash(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: u64,
        in_the_trash: bool,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .kept
                .remember_trash(transaction, project, in_the_trash, Version::of(version))
                .await?;

            Ok(())
        })
    }

    /// Forgets whether a deleted project was in the trash, and lays a tombstone at the time it was deleted,
    /// or when it is heard if that is later. A trashing heard late then changes nothing.
    pub async fn forget_project(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .kept
                .forget(transaction, project, at.max(self.clock.now()))
                .await?;

            Ok(())
        })
    }

    pub async fn forget_invitation_ticket(
        &self,
        within: Option<&mut Transaction>,
        invitation: &str,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.invitation_tickets
                .forget_ticket(transaction, invitation)
                .await?;

            Ok(())
        })
    }

    /// Erases a retired invitation's ticket, address and all, keeping a tombstone so an issue heard late keeps none.
    pub async fn retire_invitation_ticket(
        &self,
        within: Option<&mut Transaction>,
        invitation: &str,
        at: OffsetDateTime,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.invitation_tickets
                .retire_ticket(transaction, invitation, at)
                .await?;

            Ok(())
        })
    }
}
