use email::EmailAddress;
use eventsourcing::{Agent, AggregateId, ServiceError};
use throttling::{Admission, Rule};

use crate::error::GuestsError;
use crate::guest::GuestCommand;
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::mailing::OwnLink;
use crate::secrets::{AccessToken, GuestSessionDigest, LinkToken};
use crate::sessions::SignedInGuest;
use crate::subject::Subject;

/// How often one address may have an own link sent again before each further ask waits, doubling up to an hour,
/// as an account's codes are sent.
const OWN_LINKS_AGAIN: Rule = Rule::free(3);

/// What asks for own links again are counted under, for each address.
const SENDING_OWN_LINKS_AGAIN: &str = "sending-own-links-again";

impl GuestsCore {
    /// Sends a guest their own link again, to the address they joined with, through the link they joined by:
    /// a new access token is drawn, the one before lets nobody in any more, every session of theirs ends,
    /// and the new link is mailed.
    /// Nobody learns who joined: an address nobody joined with is told the same, and mailed nothing.
    pub async fn send_own_link_again(&self, token: &str, email: &str) -> Result<(), GuestsError> {
        let email = EmailAddress::new(email)?;
        self.assert_own_link_may_be_sent_to(&email).await?;
        let invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .filter(|invitation| invitation.stands() && invitation.deleted_at.is_none())
            .ok_or(GuestsError::InvitationNotThere)?;
        let Some(guest) = self.guests.joined_with(&invitation.id, &email).await? else {
            return Ok(());
        };

        self.own_link_renewed(&guest.id, &email, &guest.subject, None, &Agent::System)
            .await
    }

    /// Sends a guest their own link again from their menu, to the address they joined with, renewed as themselves;
    /// their other sessions end, the one they asked through goes on. A guest who left no address is mailed nothing.
    pub async fn send_own_link_to(&self, here: &SignedInGuest) -> Result<(), GuestsError> {
        let guest = &here.guest;
        let standing = match self.guest_events.latest(&AggregateId::from(guest)).await {
            Ok(standing) => standing.state,
            Err(ServiceError::NotFound { .. }) => return Err(GuestsError::GuestNotThere),
            Err(failure) => return Err(failure.into()),
        };
        let joined = standing.joined();
        let Some(email) = joined.who.email() else {
            return Ok(());
        };
        self.assert_own_link_may_be_sent_to(email).await?;

        self.own_link_renewed(
            guest,
            email,
            &joined.subject,
            Some(&here.session),
            &guest.acting(),
        )
        .await
    }

    /// Counts an ask to send an own link again to the address, held back once it was asked too often.
    async fn assert_own_link_may_be_sent_to(
        &self,
        email: &EmailAddress,
    ) -> Result<(), GuestsError> {
        match self
            .throttles
            .admit(
                SENDING_OWN_LINKS_AGAIN,
                email.as_str(),
                OWN_LINKS_AGAIN,
                self.clock.now(),
            )
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(GuestsError::TriesHeldBack { wait }),
        }
    }

    /// Draws a guest a new access token, the one before letting nobody in any more, and mails them their new own link.
    /// Nothing is renewed where no mail can go out, so nobody is left without a link that works.
    /// The guest's sessions end with it, all but the one kept, as the link before may have been passed on.
    async fn own_link_renewed(
        &self,
        guest: &GuestId,
        email: &EmailAddress,
        subject: &Subject,
        keeping: Option<&GuestSessionDigest>,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let Some(mailing) = self.mailing_admitted().await else {
            return Ok(());
        };
        let access_token = AccessToken::drawn();

        transacting::retrying!(&*self.transactions, |transaction| {
            self.guest_events
                .execute(
                    transaction,
                    &AggregateId::from(guest),
                    GuestCommand::RenewAccessToken(access_token.digest()),
                    agent,
                )
                .await?;
            self.sessions
                .end_those_of(transaction, guest, keeping)
                .await?;

            Ok::<_, GuestsError>(())
        })?;
        let subject_name = self.subject_name(subject).await?;
        mailing
            .own_link_sent(email, &access_token, &subject_name, OwnLink::SentAgain)
            .await;

        Ok(())
    }
}
