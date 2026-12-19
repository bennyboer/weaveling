use accounts_core::{InvitationTicket, InvitationTickets, SecretsError, TokenDigest};
use async_trait::async_trait;
use transacting::Transaction;

use super::InMemorySecrets;

#[async_trait]
impl InvitationTickets for InMemorySecrets {
    async fn keep_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<bool, SecretsError> {
        let mut kept = self.kept();
        let digest_held = kept
            .invitation_tickets
            .values()
            .any(|(held, _)| held == digest);
        let fresh = !digest_held
            && !kept.invitation_tickets.contains_key(&ticket.invitation)
            && !kept.ended_invitations.contains(&ticket.invitation);
        if fresh {
            let invitation = ticket.invitation.clone();
            self.undo_on_rollback(transaction, move |kept| {
                kept.invitation_tickets.remove(&invitation);
            })?;
            kept.invitation_tickets
                .insert(ticket.invitation.clone(), (digest.clone(), ticket.clone()));
        }

        Ok(fresh)
    }

    async fn find_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        let kept = self.kept();

        Ok(kept
            .invitation_tickets
            .iter()
            .find(|(invitation, (held, _))| {
                held == digest && !kept.ended_invitations.contains(*invitation)
            })
            .map(|(_, (_, ticket))| ticket.clone()))
    }

    async fn take_ticket(
        &self,
        transaction: &mut Transaction,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        let mut guard = self.kept();
        let kept = &mut *guard;
        let open = kept
            .invitation_tickets
            .iter()
            .find(|(invitation, (held, _))| {
                held == digest && !kept.ended_invitations.contains(*invitation)
            })
            .map(|(_, (_, ticket))| ticket.clone());
        if let Some(ticket) = &open {
            let invitation = ticket.invitation.clone();
            self.undo_on_rollback(transaction, move |kept| {
                kept.ended_invitations.remove(&invitation);
            })?;
            kept.ended_invitations.insert(ticket.invitation.clone());
        }

        Ok(open)
    }

    async fn digest_of_ticket(
        &self,
        invitation: &str,
    ) -> Result<Option<TokenDigest>, SecretsError> {
        let kept = self.kept();
        if kept.ended_invitations.contains(invitation) {
            return Ok(None);
        }

        Ok(kept
            .invitation_tickets
            .get(invitation)
            .map(|(digest, _)| digest.clone()))
    }

    async fn forget_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        if kept.ended_invitations.contains(invitation) {
            return Ok(());
        }

        let ended = invitation.to_owned();
        self.undo_on_rollback(transaction, move |kept| {
            kept.ended_invitations.remove(&ended);
        })?;
        kept.ended_invitations.insert(invitation.to_owned());

        Ok(())
    }

    async fn drop_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let held = kept.invitation_tickets.get(invitation).cloned();
        let ended = kept.ended_invitations.contains(invitation);

        let dropped = invitation.to_owned();
        self.undo_on_rollback(transaction, move |kept| {
            if let Some(held) = held {
                kept.invitation_tickets.insert(dropped.clone(), held);
            }
            if ended {
                kept.ended_invitations.insert(dropped);
            }
        })?;
        kept.invitation_tickets.remove(invitation);
        kept.ended_invitations.remove(invitation);

        Ok(())
    }
}
