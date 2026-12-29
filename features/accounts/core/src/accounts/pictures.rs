use crate::account::AccountCommand;
use crate::accounts::AccountsCore;
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::picture::PictureId;

impl AccountsCore {
    /// Shows another image as the account's picture.
    ///
    /// `drop_previous` tells that the image shown before is not wanted any more.
    pub async fn change_picture(
        &self,
        account: &AccountId,
        picture: &str,
        drop_previous: bool,
    ) -> Result<(), AccountsError> {
        let picture = PictureId::new(picture)?;

        transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::ChangePicture {
                    picture: picture.clone(),
                    drop_previous,
                },
                &account.acting(),
            )
            .await
        })
    }

    /// Shows no picture any more.
    ///
    /// `drop` tells that the image is not wanted any more.
    /// Removing a picture the account does not show changes nothing.
    pub async fn remove_picture(
        &self,
        account: &AccountId,
        drop: bool,
    ) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::RemovePicture { drop },
                &account.acting(),
            )
            .await
        })
    }
}
