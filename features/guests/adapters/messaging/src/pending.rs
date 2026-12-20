use async_trait::async_trait;
use guests_core::{GuestsCore, ReadingCopyLink, Subject};
use messaging::{Failure, Handler, Message, WithoutInbox};
use serde::{Deserialize, Serialize};

pub const SEND_PENDING: &str = "follow-up.guest-invitation.send-pending";

/// Asks for the people waiting for a reading copy to be invited, now that it is heard of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendPendingDTO {
    pub reading_copy: String,
}

/// Invites the people invited to a reading copy before it was heard of, once it is.
/// Each invitation is let go of as it goes out, so one sent already is not sent again, and it needs no inbox.
pub struct SendPendingInvitationsListener {
    guests: GuestsCore,
}

impl SendPendingInvitationsListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl Handler for SendPendingInvitationsListener {
    const NAME: &'static str = "guests-send-pending-invitations";
    const LISTENS_TO: &'static [&'static str] = &[SEND_PENDING];
    const WHEN_REFUSED: &'static str = "People invited to a reading copy made a moment ago were not invited once the guests feature heard of it. They get no link, and are dropped after an hour.";
    const WITHOUT_INBOX: WithoutInbox = WithoutInbox::Sweep;

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let asked: SendPendingDTO = message.payload_as()?;

        Ok(self
            .guests
            .send_pending_invitations_on(&Subject::ReadingCopy(ReadingCopyLink::from(
                asked.reading_copy.as_str(),
            )))
            .await?)
    }
}
