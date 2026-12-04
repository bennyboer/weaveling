use email::EmailAddress;
use eventsourcing::AggregateId;
use throttling::Rule;
use time::OffsetDateTime;

use crate::error::GuestsError;
use crate::guest::{GuestCommand, Joiner, Joining};
use crate::guest_name::GuestName;
use crate::guests::GuestsCore;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::{GuestInvitation, GuestInvitationCommand};
use crate::secrets::{AccessToken, GuestSessionToken, LinkToken, PasswordDigest};
use crate::subject::Subject;

/// How many wrong passwords a link forgives before each further try waits, doubling up to an hour.
/// Only wrong ones are counted, so a group joining through one link is never held back by those who got it right.
pub const PASSWORD_TRIES: Rule = Rule::free(5);

/// What wrong passwords are counted under, for each invitation.
const GUESSING_PASSWORDS: &str = "guessing-invitation-passwords";

/// Joining as a guest, as asked: under a name, perhaps with an address, and the password the link asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinAsked {
    pub name: String,
    pub email: Option<String>,
    pub password: Option<String>,
}

/// A guest who joined: what is open to them now, their access token, told them this once as their own link,
/// whether it was mailed to them as well, and the token of the session begun for them.
#[derive(Debug)]
pub struct Joined {
    pub guest: GuestId,
    pub subject: Subject,
    pub subject_name: String,
    pub access_token: AccessToken,
    pub mailed: bool,
    pub session: GuestSessionToken,
}

/// What a link leads to, as whoever follows it is told before joining.
/// Who shares it and what is shared are told only where it lets someone in, as a link may have been passed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedTo {
    Open {
        /// The name of whoever issued it; none once their account is gone.
        shared_by: Option<String>,
        subject_name: String,
        open_until: Option<OffsetDateTime>,
        asks_password: bool,
    },
    /// As many joined as it lets in.
    Full,
    /// What it leads to is closed.
    Closed,
}

impl GuestsCore {
    /// What the link ending with the token leads to, for anyone who follows it.
    /// A link withdrawn, deleted or never made leads nowhere, and is not there.
    pub async fn invited_to(&self, token: &str) -> Result<InvitedTo, GuestsError> {
        let invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .filter(|invitation| invitation.stands() && invitation.deleted_at.is_none())
            .ok_or(GuestsError::InvitationNotThere)?;
        let known_subject = self
            .subjects
            .known(&invitation.subject)
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        if !known_subject.is_open_at(self.clock.now()) {
            return Ok(InvitedTo::Closed);
        }
        if invitation
            .at_most
            .is_some_and(|at_most| invitation.joined >= at_most)
        {
            return Ok(InvitedTo::Full);
        }
        let shared_by = match &invitation.issued_by {
            Some(account) => self.names.name_of(account).await?,
            None => None,
        };

        Ok(InvitedTo::Open {
            shared_by,
            subject_name: self
                .subjects
                .name_of(&invitation.subject)
                .await?
                .unwrap_or_default(),
            open_until: known_subject.open_until,
            asks_password: invitation.asks_password,
        })
    }

    /// Lets someone without an account join through the link ending with the token, as a guest under the name
    /// they give: while the link works, its subject is open and it is not full, and with the password it asks.
    pub async fn join_as_guest(
        &self,
        token: &str,
        asked: JoinAsked,
    ) -> Result<Joined, GuestsError> {
        let (name, email) = guest_as_asked(&asked)?;
        let (id, invitation) = self.joinable_invitation(token).await?;
        let issued = invitation.issued();
        if let Some(digest) = &issued.password {
            self.assert_password_fits(&id, digest, asked.password.as_deref())
                .await?;
        }
        let guest = GuestId::generate(self.clock.now());
        let access_token = AccessToken::drawn();
        let session = self
            .let_join(
                &id,
                guest,
                Joining {
                    invitation: id,
                    subject: issued.subject.clone(),
                    project: issued.project.clone(),
                    through: issued.purpose.clone(),
                    who: Joiner::Named {
                        name,
                        email: email.clone(),
                        access_token: access_token.digest(),
                    },
                },
            )
            .await?;
        let subject_name = self
            .subjects
            .name_of(&issued.subject)
            .await?
            .unwrap_or_default();
        let mailed = match &email {
            Some(to) => self.own_link_mailed(to, &access_token, &subject_name).await,
            None => false,
        };

        Ok(Joined {
            guest,
            subject: issued.subject.clone(),
            subject_name,
            access_token,
            mailed,
            session,
        })
    }

    /// The invitation whose link ends with the token, as it stands, while someone may still join through it:
    /// it works, its subject is open, and it is not full.
    async fn joinable_invitation(
        &self,
        token: &str,
    ) -> Result<(GuestInvitationId, GuestInvitation), GuestsError> {
        let listed_invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        let invitation = self
            .existing_invitation(&AggregateId::from(&listed_invitation.id))
            .await?
            .state;
        if !invitation.stands() {
            return Err(GuestsError::InvitationNotThere);
        }
        let known_subject = self
            .subjects
            .known(&invitation.issued().subject)
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        if !known_subject.is_open_at(self.clock.now()) {
            return Err(GuestsError::SubjectClosed);
        }
        if invitation.is_full() {
            return Err(GuestsError::InvitationFull);
        }

        Ok((listed_invitation.id, invitation))
    }

    /// Counts the guest on the invitation, begins them, and begins a session for them,
    /// in one transaction, so no more join than it lets in; it answers the session's token.
    async fn let_join(
        &self,
        invitation: &GuestInvitationId,
        guest: GuestId,
        joining: Joining,
    ) -> Result<GuestSessionToken, GuestsError> {
        let acting = guest.acting();

        transacting::retrying!(&*self.transactions, |transaction| {
            self.invitation_events
                .execute(
                    transaction,
                    &AggregateId::from(invitation),
                    GuestInvitationCommand::Admit(guest),
                    &acting,
                )
                .await?;
            self.guest_events
                .begin(
                    transaction,
                    &AggregateId::from(&guest),
                    GuestCommand::Join(joining.clone()),
                    &acting,
                )
                .await?;

            self.session_begun(transaction, guest).await
        })
    }

    /// Ensures the password given is the one the invitation asks. Each wrong one is counted for the invitation,
    /// and once too many were tried, nothing is checked until the wait is over.
    async fn assert_password_fits(
        &self,
        invitation: &GuestInvitationId,
        digest: &PasswordDigest,
        given: Option<&str>,
    ) -> Result<(), GuestsError> {
        let about = invitation.to_string();
        let now = self.clock.now();
        if let Some(wait) = self
            .throttles
            .tries(GUESSING_PASSWORDS, &about)
            .await?
            .and_then(|tries| tries.wait_before_next(PASSWORD_TRIES, now))
        {
            return Err(GuestsError::TriesHeldBack { wait });
        }
        if digest.admits_aside(given.unwrap_or_default()).await {
            return Ok(());
        }
        self.throttles
            .count_try(GUESSING_PASSWORDS, &about, now)
            .await?;

        Err(GuestsError::PasswordWrong)
    }
}

/// The name and the address a guest asked to join with, checked; an address left blank is none.
fn guest_as_asked(asked: &JoinAsked) -> Result<(GuestName, Option<EmailAddress>), GuestsError> {
    let name = GuestName::new(&asked.name)?;
    let email = asked
        .email
        .as_deref()
        .filter(|given| !given.trim().is_empty())
        .map(EmailAddress::new)
        .transpose()?;

    Ok((name, email))
}
