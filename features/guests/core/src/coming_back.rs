use crate::catalog::GuestSummary;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::secrets::{AccessToken, GuestSessionToken};

/// A guest who came back through their own link: who they are, as listed, the name of what they read,
/// and the token of the session begun for them.
#[derive(Debug)]
pub struct CameBack {
    pub guest: GuestSummary,
    pub subject_name: String,
    pub session: GuestSessionToken,
}

impl GuestsCore {
    /// The guest whose own link ends with the token, come back, perhaps on another device,
    /// with a session begun there. A token nobody was given leads nowhere; a guest shut out is told so.
    pub async fn come_back(&self, token: &str) -> Result<CameBack, GuestsError> {
        let guest = self
            .guests
            .with_access_token(&AccessToken::given(token).digest())
            .await?
            .ok_or(GuestsError::GuestNotThere)?;
        if self.existing_guest(&guest.id).await?.is_shut_out() {
            return Err(GuestsError::ShutOut);
        }
        let subject_name = self
            .subjects
            .name_of(&guest.subject)
            .await?
            .unwrap_or_default();
        let session = transacting::retrying!(&*self.transactions, |transaction| {
            self.session_begun(transaction, guest.id).await
        })?;

        Ok(CameBack {
            guest,
            subject_name,
            session,
        })
    }
}
