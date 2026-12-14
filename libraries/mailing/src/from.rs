use lettre::message::Mailbox;

use crate::UnfitMailer;

/// What the instance is called after the name of whoever caused a mail, where `[mail] from` gives it no name.
const UNNAMED_INSTANCE: &str = "Weaveling";

/// The instance's own address every mail is sent from, as `[mail] from` names it, with or without a name.
pub(crate) fn from_address(from: &str) -> Result<Mailbox, UnfitMailer> {
    from.trim()
        .parse()
        .map_err(|_| UnfitMailer::FromAddress(from.to_owned()))
}

/// Whom a mail goes out as: the instance, as `[mail] from` names it,
/// or, where someone caused the mail, them via the instance.
/// The address is always the instance's own, so the mail is never sent as them.
/// Whatever in their name would break a line is left out.
pub(crate) fn sent_as(from: &Mailbox, caused_by: Option<&str>) -> Mailbox {
    let name = caused_by
        .map(|name| {
            name.chars()
                .filter(|each| !each.is_control())
                .collect::<String>()
        })
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());

    match name {
        Some(name) => Mailbox::new(
            Some(format!(
                "{name} via {}",
                from.name.as_deref().unwrap_or(UNNAMED_INSTANCE)
            )),
            from.email.clone(),
        ),
        None => from.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weaveling() -> Mailbox {
        crate::from::from_address("Weaveling <mail@weaveling.example>")
            .expect("an address to send from")
    }

    #[test]
    fn a_mail_nobody_caused_goes_as_the_instance() {
        // expect: without anyone, or with a name that is blank, it goes as the instance
        for caused_by in [None, Some("  ")] {
            assert_eq!(crate::from::sent_as(&weaveling(), caused_by), weaveling());
        }
    }

    #[test]
    fn a_mail_someone_caused_goes_as_them_via_the_instance_from_its_own_address() {
        // given: the instance named, and one set as an address alone
        let unnamed =
            crate::from::from_address("mail@weaveling.example").expect("an address to send from");

        // expect: both go as ada via the instance, from its own address
        for from in [weaveling(), unnamed] {
            let sent_as = crate::from::sent_as(&from, Some(" Ada Lovelace "));
            assert_eq!(sent_as.name.as_deref(), Some("Ada Lovelace via Weaveling"));
            assert_eq!(sent_as.email.to_string(), "mail@weaveling.example");
        }
    }

    #[test]
    fn a_name_that_would_break_a_line_is_left_whole_without_it() {
        // expect: what would break a line is left out of the name
        assert_eq!(
            crate::from::sent_as(&weaveling(), Some("Ada\r\nBcc: eve@example.com"))
                .name
                .as_deref(),
            Some("AdaBcc: eve@example.com via Weaveling")
        );
    }

    #[test]
    fn the_instance_sends_only_from_an_address() {
        // expect: a from that is no address is refused
        assert_eq!(
            crate::from::from_address("Weaveling"),
            Err(UnfitMailer::FromAddress("Weaveling".to_owned()))
        );
        // and: one with or without a name is taken
        for from in [
            "Weaveling <mail@weaveling.example>",
            " mail@weaveling.example ",
        ] {
            assert!(crate::from::from_address(from).is_ok());
        }
    }
}
