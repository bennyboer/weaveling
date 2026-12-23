use std::fmt::{self, Display, Formatter};

use lettre::message::Mailbox;

use crate::UnfitMailer;

/// What the instance is called after the name of whoever caused a mail, where `[mail] from` gives it no name.
const UNNAMED_INSTANCE: &str = "Weaveling";

/// The instance's own address every mail is sent from, as `[mail] from` names it, with or without a name.
/// It is written out as mail writes it, such as `Weaveling <mail@example.com>`, the name quoted where it must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FromAddress(Mailbox);

impl FromAddress {
    pub(crate) fn parsed(from: &str) -> Result<Self, UnfitMailer> {
        from.trim()
            .parse()
            .map(Self)
            .map_err(|_| UnfitMailer::FromAddress(from.to_owned()))
    }

    /// Whom a mail goes out as: the instance, as `[mail] from` names it,
    /// or, where someone caused the mail, them via the instance.
    /// The address is always the instance's own, so the mail is never sent as them.
    /// Whatever in their name would break a line is left out.
    pub(crate) fn sent_as(&self, caused_by: Option<&str>) -> Self {
        let name = caused_by
            .map(|name| {
                name.chars()
                    .filter(|each| !each.is_control())
                    .collect::<String>()
            })
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());

        match name {
            Some(name) => Self(Mailbox::new(
                Some(format!(
                    "{name} via {}",
                    self.0.name.as_deref().unwrap_or(UNNAMED_INSTANCE)
                )),
                self.0.email.clone(),
            )),
            None => self.clone(),
        }
    }

    /// The address as the SMTP mailer hands it to lettre.
    pub(crate) fn mailbox(&self) -> Mailbox {
        self.0.clone()
    }
}

impl Display for FromAddress {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weaveling() -> FromAddress {
        FromAddress::parsed("Weaveling <mail@weaveling.example>").expect("an address to send from")
    }

    #[test]
    fn a_mail_nobody_caused_goes_as_the_instance() {
        // expect: without anyone, or with a name that is blank, it goes as the instance
        for caused_by in [None, Some("  ")] {
            assert_eq!(
                weaveling().sent_as(caused_by).to_string(),
                "Weaveling <mail@weaveling.example>"
            );
        }
    }

    #[test]
    fn a_mail_someone_caused_goes_as_them_via_the_instance_from_its_own_address() {
        // given: the instance named, and one set as an address alone
        let unnamed =
            FromAddress::parsed("mail@weaveling.example").expect("an address to send from");

        // expect: both go as ada via the instance, from its own address
        for from in [weaveling(), unnamed] {
            assert_eq!(
                from.sent_as(Some(" Ada Lovelace ")).to_string(),
                "Ada Lovelace via Weaveling <mail@weaveling.example>"
            );
        }
    }

    #[test]
    fn a_name_that_would_break_a_line_is_left_whole_without_it() {
        // expect: what would break a line is left out of the name
        assert_eq!(
            weaveling()
                .sent_as(Some("Ada\r\nBcc: eve@example.com"))
                .mailbox()
                .name
                .as_deref(),
            Some("AdaBcc: eve@example.com via Weaveling")
        );
    }

    #[test]
    fn the_instance_sends_only_from_an_address() {
        // expect: a from that is no address is refused
        assert_eq!(
            FromAddress::parsed("Weaveling"),
            Err(UnfitMailer::FromAddress("Weaveling".to_owned()))
        );
        // and: one with or without a name is taken, as written
        assert_eq!(
            FromAddress::parsed(" mail@weaveling.example ")
                .expect("an address")
                .to_string(),
            "mail@weaveling.example"
        );
        assert_eq!(
            weaveling().to_string(),
            "Weaveling <mail@weaveling.example>"
        );
    }
}
