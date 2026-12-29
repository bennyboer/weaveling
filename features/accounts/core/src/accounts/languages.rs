use speech::Language;

use crate::account::AccountCommand;
use crate::accounts::AccountsCore;
use crate::error::AccountsError;
use crate::id::AccountId;

impl AccountsCore {
    /// Keeps the language the account speaks, which its mails go out in.
    /// Choosing the language it speaks already changes nothing.
    pub async fn choose_language(
        &self,
        account: &AccountId,
        language: Language,
    ) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::ChooseLanguage(language),
                &account.acting(),
            )
            .await
        })
    }
}
