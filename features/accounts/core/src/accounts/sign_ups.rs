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
use crate::ticket::InvitationToken;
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
        if self.signing_up == SigningUp::ByInvitation {
            return Err(AccountsError::SigningUpByInvitationOnly);
        }

        self.signed_up(email, name, password, None, language).await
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
            if self.operators.any_appointed().await? || !self.operators.holds_code(&code).await? {
                return Err(AccountsError::OperatorCodeWrong);
            }

            return self
                .signed_up(email, name, password, Some(&code), language)
                .await;
        }

        self.signed_up(email, name, password, None, language).await
    }

    pub(super) async fn signed_up(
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
        self.counted_mail_to(&email).await?;

        let hashed = password.hashed_aside().await;
        let id = AccountId::generate(self.clock.now());
        let claimed = transacting::retrying!(&*self.transactions, |transaction| {
            if !self.claimed(transaction, &email, &id).await? {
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
        let Some(found) = self.invitation_tickets.find_ticket(&digest).await? else {
            return Err(AccountsError::InvitationInvalid);
        };
        if self.clock.now() > found.until {
            return Err(AccountsError::InvitationExpired);
        }
        if self.signing_up == SigningUp::ByInvitation && !found.by_an_operator {
            return Err(AccountsError::InvitationNotByAnOperator);
        }
        if self.whose(&found.to).await?.is_some() {
            return Err(AccountsError::EmailAddressHasAccount);
        }
        let hashed = password.hashed_aside().await;
        transacting::retrying!(&*self.transactions, |transaction| {
            self.not_paused(&found.scope).await?;
            let Some(ticket) = self
                .invitation_tickets
                .take_ticket(transaction, &digest)
                .await?
            else {
                return Err(AccountsError::InvitationInvalid);
            };
            if self.clock.now() > ticket.until {
                return Err(AccountsError::InvitationExpired);
            }

            let id = AccountId::generate(self.clock.now());
            if !self.claimed(transaction, &ticket.to, &id).await? {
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
                .latest_within(transaction, &AggregateId::from(&id))
                .await?
                .state;

            self.session_opened_within(transaction, id, account, Stage::SignedIn, self.clock.now())
                .await
        })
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
