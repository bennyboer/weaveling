use time::OffsetDateTime;

use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::secrets::LinkToken;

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
            .filter(|invitation| invitation.works() && invitation.deleted_at.is_none())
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
}
