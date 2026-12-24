use accounts_core::MAIL_EACH_HOUR;
use guests_core::GUEST_LINKS_EACH_HOUR;
use invitations_core::INVITATIONS_EACH_HOUR;

/// How much mail the instance sends at most, so nobody can mail strangers in bulk through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MailCaps {
    /// Mails that anyone may cause to be sent, counted across the whole instance.
    /// These are codes, notices that an address already has an account, and invitations.
    pub anyone_each_hour: u32,
    /// Invitations, by the account inviting.
    pub invitations_each_hour: u32,
    /// Guests' own links, counted across the whole instance apart from the mail above,
    /// as whoever holds a link to a reading copy may cause them.
    pub guest_links_each_hour: u32,
}

impl Default for MailCaps {
    fn default() -> Self {
        Self {
            anyone_each_hour: MAIL_EACH_HOUR,
            invitations_each_hour: INVITATIONS_EACH_HOUR,
            guest_links_each_hour: GUEST_LINKS_EACH_HOUR,
        }
    }
}
