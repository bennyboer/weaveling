use limits::TriesLimit;
use time::Duration;

use crate::code::CodePurpose;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Guarded {
    SigningIn,
    SendingCodes,
    CheckingSecondFactor,
    ConfirmingPassword,
    GuessingCodes(CodePurpose),
}

impl Guarded {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SigningIn => "signing-in",
            Self::SendingCodes => "sending-codes",
            Self::CheckingSecondFactor => "checking-second-factor",
            Self::ConfirmingPassword => "confirming-password",
            Self::GuessingCodes(CodePurpose::ConfirmAddress) => "guessing-confirmation-codes",
            Self::GuessingCodes(CodePurpose::ResetPassword) => "guessing-reset-codes",
        }
    }
}

/// How many tries each guard of accounts lets in free before each further one waits.
/// The operator may set how many are free, in `[limits.tries]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountTries {
    pub signing_in: TriesLimit,
    pub sending_codes: TriesLimit,
    pub checking_second_factor: TriesLimit,
    pub confirming_password: TriesLimit,
    pub guessing_codes: TriesLimit,
}

/// The tries accounts lets in free unless the operator says otherwise.
pub const ACCOUNT_TRIES: AccountTries = AccountTries {
    signing_in: TriesLimit::free(5),
    sending_codes: TriesLimit::free(3),
    checking_second_factor: TriesLimit::free(5),
    confirming_password: TriesLimit::free(5),
    guessing_codes: TriesLimit::free(10).waiting_at_most(Duration::days(1)),
};

impl AccountTries {
    /// The limit on the tries at what is guarded.
    pub fn of(&self, guarded: Guarded) -> TriesLimit {
        match guarded {
            Guarded::SigningIn => self.signing_in,
            Guarded::SendingCodes => self.sending_codes,
            Guarded::CheckingSecondFactor => self.checking_second_factor,
            Guarded::ConfirmingPassword => self.confirming_password,
            Guarded::GuessingCodes(_) => self.guessing_codes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_in_forgives_more_than_sending_codes() {
        // expect: signing in is free five times
        assert_eq!(ACCOUNT_TRIES.of(Guarded::SigningIn), TriesLimit::free(5));
        // and: sending codes three times
        assert_eq!(
            ACCOUNT_TRIES.of(Guarded::SendingCodes),
            TriesLimit::free(3),
            "a mistyped password costs nobody anything, a code sent costs a stranger a mail"
        );
    }

    #[test]
    fn each_guarded_thing_is_counted_under_a_name_of_its_own() {
        // expect: signing in and sending codes have different names
        let names = [
            Guarded::SigningIn.as_str(),
            Guarded::SendingCodes.as_str(),
            Guarded::CheckingSecondFactor.as_str(),
            Guarded::ConfirmingPassword.as_str(),
        ];
        assert!(
            names
                .iter()
                .enumerate()
                .all(|(at, name)| !names[..at].contains(name))
        );
    }
}
