use limits::{Share, SharedRateLimit};

/// The share of the mail limit for codes to confirm an address or reset a password,
/// and word that an address has an account already.
pub const CODES: &str = "codes";

/// The share of the mail limit for notices, invitations among them.
pub const NOTICES: &str = "notices";

/// The share of the mail limit for guests' own links, which whoever holds a link to a reading copy may cause.
pub const GUEST_LINKS: &str = "guest-links";

/// Every share of the mail limit a mail is counted in.
/// A mail of none of them, such as a link to the blocks of an address, is counted in what is left.
pub const MAIL_SHARES: [&str; 3] = [CODES, NOTICES, GUEST_LINKS];

/// How many mails the instance sends at most in each `MAIL_PER`, unless told otherwise.
pub const MAIL_MOST: u32 = 200;

/// How long the mail limit is counted over before it is counted afresh, unless told otherwise.
pub const MAIL_PER: time::Duration = time::Duration::hours(1);

/// How much of the limit each share gets, in percent, unless told otherwise.
pub const MAIL_SHARES_UNLESS_TOLD: [(&str, u8); 3] =
    [(CODES, 30), (NOTICES, 30), (GUEST_LINKS, 30)];

/// How much mail the instance sends at most, so nobody can mail strangers in bulk through it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailLimit {
    /// Every mail the instance sends in each stretch of time, shared out so one kind used up holds back no other.
    /// Spam that causes notices cannot keep anyone from the codes they sign in with.
    pub shared: SharedRateLimit,
}

impl Default for MailLimit {
    fn default() -> Self {
        Self {
            shared: SharedRateLimit::new(
                MAIL_MOST,
                MAIL_PER,
                MAIL_SHARES_UNLESS_TOLD
                    .iter()
                    .map(|(name, percent)| Share {
                        name: (*name).to_owned(),
                        percent: *percent,
                    })
                    .collect(),
            )
            .expect("the shares written here fit the limit"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unless_told_codes_notices_and_guest_links_get_sixty_each_and_the_rest_twenty() {
        // given: the mail limit unless told otherwise
        let mail_limit = MailLimit::default();

        // when: each share is asked for
        let parts = [
            mail_limit.shared.limit_of(CODES).most,
            mail_limit.shared.limit_of(NOTICES).most,
            mail_limit.shared.limit_of(GUEST_LINKS).most,
            mail_limit.shared.left_to_the_rest().most,
        ];

        // then: sixty each, and twenty left to the rest
        assert_eq!(parts, [60, 60, 60, 20]);
    }
}
