use eventsourcing::{AccountId, Agent, AggregateId};
use transactions::Transaction;

use crate::error::GuestsError;
use crate::guests::{GuestsCore, INACTIVE_KEPT_FOR};
use crate::id::GuestInvitationId;
use crate::invitation::GuestInvitationCommand;

/// How many standing invitations are looked at in one go while unused ones are sought.
const INVITATIONS_LOOKED_AT_ONCE: usize = 200;

impl GuestsCore {
    /// Forgets, within the transaction, every guest who joined as an account that was deleted.
    /// Their comments stay, as the comments of a deleted account stay.
    pub async fn forget_guests_joined_as(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
    ) -> Result<(), GuestsError> {
        for joined in self.guests.joined_by(account).await? {
            self.forget_guest_within(transaction, &joined.id, false)
                .await?;
        }

        Ok(())
    }

    /// Forgets, each in a transaction of its own, no more guests than asked whose last request was
    /// longer ago than `INACTIVE_KEPT_FOR`, the longest inactive first. Only guests without an account are meant.
    /// They are not told: they can simply be invited again. It answers how many it forgot.
    pub async fn forget_inactive_guests(&self, at_most: usize) -> Result<usize, GuestsError> {
        let before = self.clock.now() - INACTIVE_KEPT_FOR;
        let inactive = self.guests.inactive_since(before, at_most).await?;
        for guest in &inactive {
            self.forget_guest(guest, false).await?;
        }

        Ok(inactive.len())
    }

    /// Withdraws, as the system, no more invitations than asked that were issued longer ago than `INACTIVE_KEPT_FOR`
    /// and that no guest is left of. Inactive guests are forgotten first, so a guest left is an account or
    /// someone active lately. A withdrawn invitation is deleted and forgotten later, as any other.
    /// It answers how many it withdrew.
    pub async fn withdraw_unused_invitations(&self, at_most: usize) -> Result<usize, GuestsError> {
        let before = self.clock.now() - INACTIVE_KEPT_FOR;
        let mut withdrawn = 0;
        let mut after: Option<GuestInvitationId> = None;
        loop {
            let standing = self
                .invitations
                .standing_issued_before(before, after.as_ref(), INVITATIONS_LOOKED_AT_ONCE)
                .await?;
            for invitation in &standing {
                if withdrawn >= at_most {
                    return Ok(withdrawn);
                }
                if !self.guests.joined_through(invitation).await?.is_empty() {
                    continue;
                }
                transactions::retrying!(&*self.transactions, |transaction| {
                    self.invitation_events
                        .execute(
                            transaction,
                            &AggregateId::from(invitation),
                            GuestInvitationCommand::Withdraw,
                            &Agent::System,
                        )
                        .await?;

                    Ok::<_, GuestsError>(())
                })?;
                withdrawn += 1;
            }
            if standing.len() < INVITATIONS_LOOKED_AT_ONCE {
                return Ok(withdrawn);
            }
            after = standing.last().copied();
        }
    }
}
