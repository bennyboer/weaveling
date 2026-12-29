use accounts_core::{InvitationTicket, InvitationTickets, SecretsError, TokenDigest};
use async_trait::async_trait;
use time::OffsetDateTime;
use transactions::Transaction;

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
            && !kept.ended_invitations.contains(&ticket.invitation)
            && !kept.retired_invitations.contains_key(&ticket.invitation);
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

    async fn retire_ticket(
        &self,
        transaction: &mut Transaction,
        invitation: &str,
        at: OffsetDateTime,
    ) -> Result<(), SecretsError> {
        let mut kept = self.kept();
        let held = kept.invitation_tickets.get(invitation).cloned();
        let ended = kept.ended_invitations.contains(invitation);
        let retired = kept.retired_invitations.get(invitation).copied();

        let retiring = invitation.to_owned();
        self.undo_on_rollback(transaction, move |kept| {
            if let Some(held) = held {
                kept.invitation_tickets.insert(retiring.clone(), held);
            }
            if ended {
                kept.ended_invitations.insert(retiring.clone());
            }
            match retired {
                Some(retired) => kept.retired_invitations.insert(retiring, retired),
                None => kept.retired_invitations.remove(&retiring),
            };
        })?;
        kept.invitation_tickets.remove(invitation);
        kept.ended_invitations.remove(invitation);
        kept.retired_invitations
            .entry(invitation.to_owned())
            .or_insert(at);

        Ok(())
    }

    async fn forget_tombstones_of_tickets_retired_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        let mut kept = self.kept();
        let mut old: Vec<(OffsetDateTime, String)> = kept
            .retired_invitations
            .iter()
            .filter(|(_, retired_at)| **retired_at < before)
            .map(|(invitation, retired_at)| (*retired_at, invitation.clone()))
            .collect();
        old.sort();
        old.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));

        let forgotten = old.clone();
        self.undo_on_rollback(transaction, move |kept| {
            kept.retired_invitations.extend(
                forgotten
                    .into_iter()
                    .map(|(retired_at, invitation)| (invitation, retired_at)),
            );
        })?;
        for (_, invitation) in &old {
            kept.retired_invitations.remove(invitation);
        }

        Ok(u64::try_from(old.len()).unwrap_or(u64::MAX))
    }
}
