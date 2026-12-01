use time::OffsetDateTime;
use transacting::Transaction;

use crate::error::GuestsError;
use crate::guest_session::GuestSession;
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::secrets::GuestSessionToken;

impl GuestsCore {
    /// Begins a session for the guest on this device, within the transaction; its token is told this once.
    pub(crate) async fn session_begun(
        &self,
        transaction: &mut Transaction,
        guest: GuestId,
    ) -> Result<GuestSessionToken, GuestsError> {
        let token = GuestSessionToken::drawn();
        self.sessions
            .open(
                transaction,
                &token.digest(),
                &GuestSession::begun(guest, self.clock.now()),
            )
            .await?;

        Ok(token)
    }

    /// Forgets no more than asked of the sessions that ran out before a time, the oldest first; it answers how many.
    pub async fn forget_sessions_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            Ok::<_, GuestsError>(
                self.sessions
                    .forget_run_out_before(transaction, before, at_most)
                    .await?,
            )
        })
    }
}
