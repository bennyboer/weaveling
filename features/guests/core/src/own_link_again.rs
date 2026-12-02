use email::EmailAddress;
use eventsourcing::{Agent, AggregateId};
use throttling::{Admission, Rule};

use crate::error::GuestsError;
use crate::guest::GuestCommand;
use crate::guests::GuestsCore;
use crate::mailing::OwnLink;
use crate::secrets::{AccessToken, LinkToken};

/// How often one address may have an own link sent again before each further ask waits, doubling up to an hour,
/// as an account's codes are sent.
const OWN_LINKS_AGAIN: Rule = Rule::free(3);

/// What asks for own links again are counted under, for each address.
const SENDING_OWN_LINKS_AGAIN: &str = "sending-own-links-again";

impl GuestsCore {
    /// Sends a guest their own link again, to the address they joined with, through the link they joined by:
    /// a new access token is drawn, the one before lets nobody in any more, and the new link is mailed.
    /// Nobody learns who joined: an address nobody joined with is told the same, and mailed nothing.
    /// Nothing is renewed where no mail can go out, so nobody is left without a link that works.
    // TODO G8: the guest's sessions ended as well, as the link before may have been passed on.
    pub async fn send_own_link_again(&self, token: &str, email: &str) -> Result<(), GuestsError> {
        let email = EmailAddress::new(email)?;
        if let Admission::Wait(wait) = self
            .throttles
            .admit(
                SENDING_OWN_LINKS_AGAIN,
                email.as_str(),
                OWN_LINKS_AGAIN,
                self.clock.now(),
            )
            .await?
        {
            return Err(GuestsError::TriesHeldBack { wait });
        }
        let invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .filter(|invitation| invitation.stands() && invitation.deleted_at.is_none())
            .ok_or(GuestsError::InvitationNotThere)?;
        let Some(guest) = self.guests.joined_with(&invitation.id, &email).await? else {
            return Ok(());
        };
        let Some(mailing) = self.mailing_admitted().await else {
            return Ok(());
        };
        let access_token = AccessToken::drawn();

        transacting::retrying!(&*self.transactions, |transaction| {
            self.guest_events
                .execute(
                    transaction,
                    &AggregateId::from(&guest.id),
                    GuestCommand::RenewAccessToken(access_token.digest()),
                    &Agent::System,
                )
                .await?;

            Ok::<_, GuestsError>(())
        })?;
        let subject_name = self.subject_name(&guest.subject).await?;
        mailing
            .own_link_sent(&email, &access_token, &subject_name, OwnLink::SentAgain)
            .await;

        Ok(())
    }
}
