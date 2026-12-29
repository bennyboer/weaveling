use eventsourcing::AggregateId;
use mailing::{Block, Foot, Letter};
use speech::Language;

use super::AccountsCore;
use crate::account::AccountCommand;
use crate::code::CodePurpose;
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::mail_words::MAIL_WORDS;
use crate::name::AccountName;
use crate::operator::OperatorCode;
use crate::password::Password;
use crate::session::{SessionToken, Stage, TokenDigest};
use crate::signing_up::SigningUp;
use crate::ticket::{InvitationTicket, InvitationToken};
use email::EmailAddress;

use super::sessions::SignedIn;

impl AccountsCore {
    /// Signs up, mailing the code that confirms the address in the language asked in.
    pub async fn sign_up(
        &self,
        email: &str,
        name: &str,
        password: &str,
        language: Language,
    ) -> Result<(), AccountsError> {
        self.assert_anyone_may_sign_up()?;

        self.sign_up_with(email, name, password, None, language)
            .await
    }

    /// Signs up with the operator code, where signing up is by invitation.
    /// Once somebody operates the instance, every code is refused as wrong.
    /// So the refusal does not tell whether the instance has an operator.
    pub async fn sign_up_to_operate(
        &self,
        email: &str,
        name: &str,
        password: &str,
        code: &str,
        language: Language,
    ) -> Result<(), AccountsError> {
        if self.signing_up == SigningUp::ByInvitation {
            let code = OperatorCode::presented(code).digest();
            self.assert_operator_code_right(&code).await?;

            return self
                .sign_up_with(email, name, password, Some(&code), language)
                .await;
        }

        self.sign_up_with(email, name, password, None, language)
            .await
    }

    pub(super) async fn sign_up_with(
        &self,
        email: &str,
        name: &str,
        password: &str,
        holding: Option<&TokenDigest>,
        language: Language,
    ) -> Result<(), AccountsError> {
        let email = EmailAddress::new(email)?;
        let name = AccountName::new(name)?;
        let password = Password::new(password)?;
        self.assert_may_mail(&email).await?;

        let hashed = password.hashed_aside().await;
        let id = AccountId::generate(self.clock.now());
        let claimed = transactions::retrying!(&*self.transactions, |transaction| {
            if !self.claim_address(transaction, &email, &id).await? {
                return Ok(false);
            }
            if let Some(code) = holding
                && !self.operators.hold_code(transaction, code, &id).await?
            {
                return Err(AccountsError::OperatorCodeWrong);
            }
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&id),
                    AccountCommand::SignUp(email.clone(), name.clone()),
                    &id.acting(),
                )
                .await?;
            self.passwords.keep(transaction, &id, &hashed).await?;

            Ok::<_, AccountsError>(true)
        })?;
        if !claimed {
            return self.tell_already_signed_up(&email, language).await;
        }

        self.mail_code(&id, &email, CodePurpose::ConfirmAddress, language)
            .await
    }

    pub async fn sign_up_by_invitation(
        &self,
        token: &str,
        name: &str,
        password: &str,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let name = AccountName::new(name)?;
        let password = Password::new(password)?;
        let digest = InvitationToken::presented(token).digest();
        let found = self.invitation_ticket(&digest).await?;
        self.assert_not_expired(&found)?;
        self.assert_invitation_lets_sign_up(&found)?;
        self.assert_no_account_for(&found.to).await?;
        let hashed = password.hashed_aside().await;
        transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_takes_invitations(transaction, &found.scope)
                .await?;
            let ticket = self.take_invitation_ticket(transaction, &digest).await?;
            self.assert_not_expired(&ticket)?;

            let id = AccountId::generate(self.clock.now());
            if !self.claim_address(transaction, &ticket.to, &id).await? {
                return Err(AccountsError::EmailAddressHasAccount);
            }
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(&id),
                    AccountCommand::SignUpByInvitation {
                        email: ticket.to.clone(),
                        name: name.clone(),
                        invitation: ticket.invitation,
                    },
                    &id.acting(),
                )
                .await?;
            self.passwords.keep(transaction, &id, &hashed).await?;
            let account = self
                .events
                .latest(Some(&mut *transaction), &AggregateId::from(&id))
                .await?
                .state;

            self.open_session_within(transaction, id, account, Stage::SignedIn, self.clock.now())
                .await
        })
    }

    /// The invitation ticket a token stands for, as it is kept.
    async fn invitation_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<InvitationTicket, AccountsError> {
        self.invitation_tickets
            .find_ticket(digest)
            .await?
            .ok_or(AccountsError::InvitationInvalid)
    }

    /// Refuses where signing up is by invitation alone.
    fn assert_anyone_may_sign_up(&self) -> Result<(), AccountsError> {
        if self.signing_up == SigningUp::ByInvitation {
            return Err(AccountsError::SigningUpByInvitationOnly);
        }

        Ok(())
    }

    /// Refuses an operator code the instance does not hold, and every code once somebody operates it.
    async fn assert_operator_code_right(&self, code: &TokenDigest) -> Result<(), AccountsError> {
        if self.operators.any_appointed().await? || !self.operators.holds_code(code).await? {
            return Err(AccountsError::OperatorCodeWrong);
        }

        Ok(())
    }

    /// Refuses an invitation no operator sent, where signing up is by invitation alone.
    fn assert_invitation_lets_sign_up(
        &self,
        found: &InvitationTicket,
    ) -> Result<(), AccountsError> {
        if self.signing_up == SigningUp::ByInvitation && !found.by_an_operator {
            return Err(AccountsError::InvitationNotByAnOperator);
        }

        Ok(())
    }

    /// Refuses an address that an account holds already.
    async fn assert_no_account_for(&self, email: &EmailAddress) -> Result<(), AccountsError> {
        if self.whose(None, email).await?.is_some() {
            return Err(AccountsError::EmailAddressHasAccount);
        }

        Ok(())
    }

    pub(super) async fn tell_already_signed_up(
        &self,
        email: &EmailAddress,
        language: Language,
    ) -> Result<(), AccountsError> {
        let say = |message: &str| MAIL_WORDS.say(language, message, &[]);
        let letter = Letter {
            heading: say("already-heading"),
            blocks: vec![Block::Text(say("already-told"))],
            foot: vec![Foot::Why(say("already-why"))],
        };

        Ok(self
            .mailer
            .send(letter.mail(&email.to_string(), say("already-subject"), None, language))
            .await?)
    }
}
