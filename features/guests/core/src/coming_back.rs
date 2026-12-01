use crate::catalog::GuestSummary;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::secrets::AccessToken;

/// A guest who came back through their own link: who they are, as listed, and the name of what they read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameBack {
    pub guest: GuestSummary,
    pub subject_name: String,
}

impl GuestsCore {
    /// The guest whose own link ends with the token, come back, perhaps on another device.
    /// A token nobody was given leads nowhere.
    pub async fn come_back(&self, token: &str) -> Result<CameBack, GuestsError> {
        let guest = self
            .guests
            .with_access_token(&AccessToken::given(token).digest())
            .await?
            .ok_or(GuestsError::GuestNotThere)?;
        let subject_name = self
            .subjects
            .name_of(&guest.subject)
            .await?
            .unwrap_or_default();

        Ok(CameBack {
            guest,
            subject_name,
        })
    }
}
