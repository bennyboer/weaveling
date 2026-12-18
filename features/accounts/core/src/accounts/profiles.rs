use eventsourcing::ServiceError;

use crate::accounts::AccountsCore;
use crate::error::AccountsError;
use crate::id::AccountId;

/// Someone as others who know them see them: the name they signed up with, and the picture they show if any.
/// Their address stays theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub account: AccountId,
    pub name: String,
    pub picture: Option<String>,
}

impl AccountsCore {
    /// Someone's profile, for themselves and for whoever shares a project with them;
    /// to anyone else they are not there.
    pub async fn profile(
        &self,
        account: &AccountId,
        asking: &AccountId,
    ) -> Result<Profile, AccountsError> {
        self.assert_known_to(asking, account).await?;
        let standing = match self.get(account).await {
            Ok(standing) => standing,
            Err(AccountsError::Events(ServiceError::NotFound { .. })) => {
                return Err(AccountsError::ProfileNotThere);
            }
            Err(failed) => return Err(failed),
        };

        Ok(Profile {
            account: *account,
            name: standing.state.name().to_string(),
            picture: standing
                .state
                .picture()
                .map(|picture| picture.as_str().to_owned()),
        })
    }

    /// Refuses, as not there, unless whoever asks is the account itself
    /// or shares a project with it that is neither disbanded nor in the trash.
    async fn assert_known_to(
        &self,
        asking: &AccountId,
        account: &AccountId,
    ) -> Result<(), AccountsError> {
        if asking == account || self.catalog.share_a_project(asking, account).await? {
            Ok(())
        } else {
            Err(AccountsError::ProfileNotThere)
        }
    }
}
