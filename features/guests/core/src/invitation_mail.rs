use email::EmailAddress;
use mailing::Mail;
use time::OffsetDateTime;

use crate::secrets::LinkToken;

/// What an invitation's mail tells of what is shared, beside its link:
/// who invites, the work and the subject of it, and until when it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shared {
    /// The name of whoever invites; none where it is not known.
    pub(crate) by: Option<String>,
    pub(crate) work_name: Option<String>,
    pub(crate) subject_name: String,
    pub(crate) open_until: Option<OffsetDateTime>,
}

/// The link an invitation's mail leads to, and whether it asks a password.
pub(crate) struct Link<'a> {
    pub(crate) token: &'a LinkToken,
    pub(crate) asks_password: bool,
}

/// The mail inviting an address to what is shared.
/// It never holds the password: where the link asks one, it says whoever invites gives it separately.
pub(crate) fn invitation_mail(
    to: &EmailAddress,
    origin: &str,
    link: Link,
    shared: &Shared,
) -> Mail {
    let address = format!("{origin}/shared/{}", link.token.as_str());
    let who = shared.by.as_deref().unwrap_or("Whoever invited you");
    let whom = shared.by.as_deref().unwrap_or("whoever invited you");
    let what = match &shared.work_name {
        Some(work_name) => format!("\u{201c}{}\u{201d} of {work_name}", shared.subject_name),
        None => format!("\u{201c}{}\u{201d}", shared.subject_name),
    };
    let until = match shared.open_until {
        Some(until) => format!(", until {}", day_of(until)),
        None => String::new(),
    };
    let password = if link.asks_password {
        format!(
            "You need a password to join. {who} gives it to you separately, by mail, by message or in person; it is never part of this mail. If you don't have it yet, ask {whom}.\n\n"
        )
    } else {
        String::new()
    };

    Mail {
        to: to.to_string(),
        subject: subject_of(shared),
        body: format!(
            "{who} shares {what} with you on the Weaveling instance at {origin}. Read it and comment on any passage{until}.\n\n{password}Start reading: {address}\n\nThis link is for you alone. Only one person can join through it, so please don't pass it on. You need no account; you give your name when you join.\n\nYou get this mail because {whom} typed your address."
        ),
    }
}

fn subject_of(shared: &Shared) -> String {
    let named = match &shared.work_name {
        Some(work_name) => format!("{work_name} \u{b7} {}", shared.subject_name),
        None => shared.subject_name.clone(),
    };

    match &shared.by {
        Some(by) => format!("{by} invites you to read \u{201c}{named}\u{201d}"),
        None => format!("You are invited to read \u{201c}{named}\u{201d}"),
    }
}

fn day_of(moment: OffsetDateTime) -> String {
    format!("{} {} {}", moment.day(), moment.month(), moment.year())
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::*;

    fn lena() -> EmailAddress {
        EmailAddress::new("lena@example.org").expect("an address is fine")
    }

    fn shared_by_ada() -> Shared {
        Shared {
            by: Some("Ada Lindqvist".to_owned()),
            work_name: Some("The Loom".to_owned()),
            subject_name: "Draft for the writing group".to_owned(),
            open_until: Some(
                Date::from_calendar_date(2026, Month::December, 17)
                    .and_then(|day| day.with_hms(23, 0, 0))
                    .expect("a moment that exists")
                    .assume_utc(),
            ),
        }
    }

    fn mailed(asks_password: bool, shared: &Shared) -> Mail {
        let token = LinkToken::kept("token".to_owned());
        let link = Link {
            token: &token,
            asks_password,
        };

        invitation_mail(&lena(), "https://weaveling.example", link, shared)
    }

    #[test]
    fn the_mail_tells_who_shares_what_until_when_and_leads_to_the_link() {
        // when: ada's invitation to the loom's draft is mailed to lena
        let mail = mailed(false, &shared_by_ada());

        // then: it tells who shares which work's copy, until when, and leads to the link
        assert_eq!(mail.to, "lena@example.org");
        assert_eq!(
            mail.subject,
            "Ada Lindqvist invites you to read \u{201c}The Loom \u{b7} Draft for the writing group\u{201d}"
        );
        assert!(mail.body.starts_with(
            "Ada Lindqvist shares \u{201c}Draft for the writing group\u{201d} of The Loom with you"
        ));
        assert!(mail.body.contains("until 17 December 2026."));
        assert!(
            mail.body
                .contains("Start reading: https://weaveling.example/shared/token")
        );
        // and: no word of a password, as the link asks none
        assert!(!mail.body.contains("password"));
    }

    #[test]
    fn a_link_asking_a_password_has_its_mail_say_one_comes_from_whoever_invites() {
        // when: a link asking a password is mailed
        let mail = mailed(true, &shared_by_ada());

        // then: the mail says one is needed, given by ada separately, never in the mail
        assert!(mail.body.contains(
            "You need a password to join. Ada Lindqvist gives it to you separately, by mail, by message or in person; it is never part of this mail. If you don't have it yet, ask Ada Lindqvist."
        ));
    }

    #[test]
    fn a_mail_names_no_one_no_work_and_no_end_where_none_is_known() {
        // given: nothing known of who shares it, of the work, or of an end
        let shared = Shared {
            by: None,
            work_name: None,
            open_until: None,
            ..shared_by_ada()
        };

        // when: it is mailed, asking a password
        let mail = mailed(true, &shared);

        // then: it speaks of whoever invited lena, and of the copy alone, without an end
        assert_eq!(
            mail.subject,
            "You are invited to read \u{201c}Draft for the writing group\u{201d}"
        );
        assert!(mail.body.starts_with(
            "Whoever invited you shares \u{201c}Draft for the writing group\u{201d} with you"
        ));
        assert!(mail.body.contains("on any passage.\n\n"));
        assert!(mail.body.contains("ask whoever invited you."));
        assert!(
            mail.body
                .ends_with("because whoever invited you typed your address.")
        );
    }
}
