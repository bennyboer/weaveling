use invitations_core::INVITATIONS_EACH_HOUR;
use throttling::{HourlyBudget, Share};

/// The share of the mail budget for codes to confirm an address or reset a password,
/// and word that an address has an account already.
pub const CODES: &str = "codes";

/// The share of the mail budget for notices, invitations among them.
pub const NOTICES: &str = "notices";

/// The share of the mail budget for guests' own links, which whoever holds a link to a reading copy may cause.
pub const GUEST_LINKS: &str = "guest-links";

/// Every share of the mail budget a mail is counted in.
/// A mail of none of them, such as a link to the blocks of an address, is counted in what is left.
pub const MAIL_SHARES: [&str; 3] = [CODES, NOTICES, GUEST_LINKS];

/// How many mails the instance sends each hour at most, unless told otherwise.
pub const MAIL_EACH_HOUR: u32 = 200;

/// How much of the budget each share gets, in percent, unless told otherwise.
pub const MAIL_SHARES_UNLESS_TOLD: [(&str, u8); 3] =
    [(CODES, 30), (NOTICES, 30), (GUEST_LINKS, 30)];

/// How much mail the instance sends at most, so nobody can mail strangers in bulk through it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailCaps {
    /// Every mail the instance sends each hour, shared out so one kind used up holds back no other.
    /// Spam that causes notices cannot keep anyone from the codes they sign in with.
    pub budget: HourlyBudget,
    /// Invitations, by the account inviting.
    pub invitations_each_hour: u32,
}

impl Default for MailCaps {
    fn default() -> Self {
        Self {
            budget: HourlyBudget::new(
                MAIL_EACH_HOUR,
                MAIL_SHARES_UNLESS_TOLD
                    .iter()
                    .map(|(name, percent)| Share {
                        name: (*name).to_owned(),
                        percent: *percent,
                    })
                    .collect(),
            )
            .expect("the shares written here fit the budget"),
            invitations_each_hour: INVITATIONS_EACH_HOUR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unless_told_codes_notices_and_guest_links_get_sixty_each_and_the_rest_twenty() {
        // given: the mail caps unless told otherwise
        let caps = MailCaps::default();

        // when: each share is asked for
        let parts = [
            caps.budget.each_hour_of(CODES),
            caps.budget.each_hour_of(NOTICES),
            caps.budget.each_hour_of(GUEST_LINKS),
            caps.budget.left_to_the_rest(),
        ];

        // then: sixty each, and twenty left to the rest
        assert_eq!(parts, [60, 60, 60, 20]);
    }
}
