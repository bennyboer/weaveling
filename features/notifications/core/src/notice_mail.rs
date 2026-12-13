use email::EmailAddress;
use mailing::{Block, Foot, Letter, Link, Mail};
use speech::Language;
use time::OffsetDateTime;

use crate::address_key::UnsubscribeToken;
use crate::notice::{About, InvitedInto, Recipient, Role, Sharable, Shared};
use crate::notifications::Names;

/// The mail a notice goes out as, to its recipient's address, its links leading to the instance at `origin`.
/// Every one ends with the link that stops every mail from the instance to the address.
pub(crate) fn notice_mail(
    to: &EmailAddress,
    origin: &str,
    recipient: &Recipient,
    about: &About,
    names: &Names,
    unsubscribe_token: &UnsubscribeToken,
) -> Mail {
    let Told {
        subject,
        mut letter,
    } = crate::notice_mail::told(origin, recipient, about, names);
    letter.foot.push(Foot::WayOut {
        label: format!("No more mails from {}", mailing::host_of(origin)),
        link: Link::into_instance(
            origin,
            &format!("/unsubscribe#{}", unsubscribe_token.as_str()),
        ),
    });

    Mail {
        unsubscribe_link: Some(format!(
            "{origin}/api/notifications/unsubscribe?token={}",
            unsubscribe_token.as_str()
        )),
        // TODO M2b
        ..letter.mail(&to.to_string(), subject, Some(origin), Language::English)
    }
}

/// What a notice's mail tells: its subject, and the letter it is laid out as, before the way to stop every mail.
struct Told {
    subject: String,
    letter: Letter,
}

/// What a notice's mail tells, before the way to stop every mail.
/// It names whoever acted and the project as the bell does, and says so where neither is known by name.
/// An account's mail ends with the way to its settings; a bare address is told why it got the mail.
fn told(origin: &str, recipient: &Recipient, about: &About, names: &Names) -> Told {
    let host = mailing::host_of(origin);
    let work = about
        .project()
        .and_then(|project| names.projects.get(project))
        .map(String::as_str);
    let project = work.unwrap_or("a project");
    let by = |account| names.people.get(account).map(String::as_str);
    let link = |path: String| Link::into_instance(origin, &path);
    let settings = vec![
        Foot::Why("You get this mail because of your notification settings.".to_owned()),
        Foot::WayOut {
            label: "Change which mails you get".to_owned(),
            link: link("/account/notifications".to_owned()),
        },
    ];
    let typed_by = |who: Option<&str>| {
        Foot::Why(format!(
            "You get this mail because {} typed your address.",
            who.unwrap_or("whoever invited you")
        ))
    };

    match about {
        About::Mentioned {
            project: in_project,
            feedback,
            by: who,
            as_guest_in,
        } => {
            let who = by(who).unwrap_or("Someone");
            let comment = match as_guest_in {
                Some(Sharable::ReadingCopy(copy)) => {
                    format!("/shared-with-you/reading-copy/{copy}?feedback={feedback}")
                }
                None => format!("/projects/{in_project}/feedback/{feedback}"),
            };

            Told {
                subject: format!("{who} mentioned you in {project}"),
                letter: Letter {
                    heading: format!("{who} mentioned you"),
                    blocks: vec![
                        Block::Text(format!("{who} mentioned you in a comment in {project}.")),
                        Block::Button {
                            label: "Open the comment".to_owned(),
                            link: link(comment),
                        },
                    ],
                    foot: settings,
                },
            }
        }
        About::RoleChanged {
            project: in_project,
            role,
            by: who,
        } => {
            let role = crate::notice_mail::as_whom(*role);
            let now = format!("You are now {role} of {project}");
            let mut blocks = Vec::new();
            if let Some(who) = who.as_ref().and_then(by) {
                blocks.push(Block::Text(format!("{who} made you {role} of {project}.")));
            }
            blocks.push(Block::Button {
                label: "Open the project".to_owned(),
                link: link(format!("/projects/{in_project}/write")),
            });

            Told {
                subject: now.clone(),
                letter: Letter {
                    heading: now,
                    blocks,
                    foot: settings,
                },
            }
        }
        About::GuestMentioned {
            feedback,
            subject_name,
            token,
            by: who,
            ..
        } => {
            let who = who.as_ref().and_then(by).unwrap_or("Someone");

            Told {
                subject: format!("{who} mentioned you in {subject_name}"),
                letter: Letter {
                    heading: format!("{who} mentioned you"),
                    blocks: vec![
                        Block::Text(format!(
                            "{who} mentioned you in a comment on {subject_name}."
                        )),
                        Block::Button {
                            label: "Open the comment".to_owned(),
                            link: link(format!("/guest/sign-in?feedback={feedback}#{token}")),
                        },
                        Block::Note(
                            "The link signs you in once, within seven days. After that, your own link still brings you back."
                                .to_owned(),
                        ),
                    ],
                    foot: vec![Foot::Why(
                        "You get this mail because you asked to be told by mail when someone mentions you. \
                         To stop these mails, follow the link, open the menu under your name and turn off \"Mail me when I am mentioned\"."
                            .to_owned(),
                    )],
                },
            }
        }
        About::SharedWithYou {
            shared,
            token,
            forget_token,
            asks_password,
            by: who,
            ..
        } => {
            let invited = Invited {
                by: who.as_ref().and_then(by),
                work,
                shared,
                asks_password: *asks_password,
            };
            let mut letter = crate::notice_mail::invitation(origin, token, &invited);
            let forget = Foot::WayOut {
                label: "Forget this invitation and my address".to_owned(),
                link: link(format!("/guest/forget#{forget_token}")),
            };
            letter.foot = match recipient {
                Recipient::Account(_) => settings.into_iter().chain([forget]).collect(),
                Recipient::Address(_) => {
                    letter.blocks.push(Block::Text(
                        "You need no account. You give your name when you join.".to_owned(),
                    ));
                    vec![typed_by(invited.by), forget]
                }
            };

            Told {
                subject: crate::notice_mail::invitation_subject(&invited),
                letter,
            }
        }
        About::Invited {
            into,
            token,
            by: who,
            ..
        } => {
            let who = who.as_ref().and_then(by);
            let inviting = who.map_or("You are invited".to_owned(), |who| {
                format!("{who} invites you")
            });
            let (subject, heading, said, label) = match into {
                InvitedInto::Instance => (
                    "You are invited to Weaveling".to_owned(),
                    match who {
                        Some(who) => format!("{who} invites you to Weaveling"),
                        None => "You are invited to Weaveling".to_owned(),
                    },
                    format!("{inviting} to sign up to the Weaveling instance at {host}."),
                    "Sign up".to_owned(),
                ),
                InvitedInto::Project { role, .. } => {
                    let role = crate::notice_mail::as_whom(*role);
                    (
                        match who {
                            Some(who) => format!("{who} invites you to {project}"),
                            None => format!("You are invited to {project}"),
                        },
                        format!("Work on {project} as {role}"),
                        format!(
                            "{inviting} to work on {project} as {role}, on the Weaveling instance at {host}."
                        ),
                        format!("Join {project}"),
                    )
                }
            };

            Told {
                subject,
                letter: Letter {
                    heading,
                    blocks: vec![
                        Block::Text(said),
                        Block::Button {
                            label,
                            link: link(format!("/invitation#{token}")),
                        },
                        Block::Note(
                            "The link works for seven days. If you did not expect this, you can ignore this mail."
                                .to_owned(),
                        ),
                    ],
                    foot: match recipient {
                        Recipient::Account(_) => settings,
                        Recipient::Address(_) => vec![typed_by(who)],
                    },
                },
            }
        }
        About::NotDelivered {
            to: undelivered, ..
        } => Told {
            subject: format!("A notice for {undelivered} could not be delivered"),
            letter: Letter {
                heading: "A notice could not be delivered".to_owned(),
                blocks: vec![
                    Block::Text(format!(
                        "A notice for {undelivered} about {project} could not be delivered."
                    )),
                    Block::Button {
                        label: "Open Weaveling".to_owned(),
                        link: link("/".to_owned()),
                    },
                ],
                foot: settings,
            },
        },
    }
}

/// What an invitation's mail tells beside its link: who invites, the work, what of it is shared,
/// and whether the link asks a password.
struct Invited<'a> {
    by: Option<&'a str>,
    work: Option<&'a str>,
    shared: &'a Shared,
    asks_password: bool,
}

fn invitation_subject(invited: &Invited) -> String {
    let name = &invited.shared.name;
    let named = match invited.work {
        Some(work) => format!("{work} \u{b7} {name}"),
        None => name.clone(),
    };

    match invited.by {
        Some(by) => format!("{by} invites you to read \u{201c}{named}\u{201d}"),
        None => format!("You are invited to read \u{201c}{named}\u{201d}"),
    }
}

/// An invitation's letter before its foot: the work and what of it is shared, the link, and whether it asks a password.
/// It never holds the password: where the link asks one, it says whoever invites gives it separately.
fn invitation(origin: &str, token: &str, invited: &Invited) -> Letter {
    let who = invited.by.unwrap_or("Whoever invited you");
    let whom = invited.by.unwrap_or("whoever invited you");
    let mut blocks = vec![
        Block::Item {
            above: invited.work.map(str::to_owned),
            name: invited.shared.name.clone(),
            below: invited
                .shared
                .open_until
                .map(|until| format!("Open until {}", crate::notice_mail::day_of(until))),
        },
        Block::Text(format!(
            "Read it on the Weaveling instance at {} and comment on any passage.",
            mailing::host_of(origin)
        )),
    ];
    if invited.asks_password {
        blocks.push(Block::Note(format!(
            "You need a password to join. {who} gives it to you separately, by mail, by message or in person. It is never part of this mail. If you don't have it yet, ask {whom}."
        )));
    }
    blocks.push(Block::Button {
        label: "Start reading".to_owned(),
        link: Link::into_instance(origin, &format!("/shared/{token}")),
    });
    blocks.push(Block::Note(
        "This link is for you alone. Only one person can join through it, so please don't pass it on."
            .to_owned(),
    ));

    Letter {
        heading: match invited.by {
            Some(by) => format!("{by} shares a reading copy with you"),
            None => "A reading copy is shared with you".to_owned(),
        },
        blocks,
        foot: Vec::new(),
    }
}

fn day_of(moment: OffsetDateTime) -> String {
    format!("{} {} {}", moment.day(), moment.month(), moment.year())
}

fn as_whom(role: Role) -> &'static str {
    match role {
        Role::Owner => "an owner",
        Role::Author => "an author",
        Role::Reader => "a reader",
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::AccountId;

    use time::{Date, Month};

    use super::*;
    use crate::notice::{
        FeedbackLink, GuestInvitationLink, InvitationLink, ProjectLink, ReadingCopyLink, Sharable,
    };

    const ORIGIN: &str = "https://weaveling.example";
    const SETTINGS: &str = "You get this mail because of your notification settings.\n\n\
                            Change which mails you get:\nhttps://weaveling.example/account/notifications\n\n";
    const NO_MORE: &str = "No more mails from weaveling.example:\n\
                           https://weaveling.example/unsubscribe#token_for_the_line";

    fn bo() -> EmailAddress {
        EmailAddress::new("bo@example.org").expect("an address is fine")
    }

    fn lena() -> EmailAddress {
        EmailAddress::new("lena@example.org").expect("an address is fine")
    }

    fn known() -> Names {
        Names {
            people: [(AccountId::from("account_ada"), "Ada Lovelace".to_owned())].into(),
            projects: [(ProjectLink::from("project_1"), "The Loom".to_owned())].into(),
        }
    }

    fn mentioned() -> About {
        About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: None,
        }
    }

    fn made_an_author(by: Option<&str>) -> About {
        About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
            by: by.map(AccountId::from),
        }
    }

    fn the_draft_shared(by: Option<&str>, asks_password: bool) -> About {
        About::SharedWithYou {
            project: ProjectLink::from("project_1"),
            shared: Shared {
                what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                name: "Draft for the writing group".to_owned(),
                open_until: Some(
                    Date::from_calendar_date(2026, Month::December, 17)
                        .and_then(|day| day.with_hms(23, 0, 0))
                        .expect("a moment that exists")
                        .assume_utc(),
                ),
            },
            invitation: GuestInvitationLink::from("guest_invitation_1"),
            token: "token".to_owned(),
            forget_token: "forget_token".to_owned(),
            asks_password,
            by: by.map(AccountId::from),
        }
    }

    fn mailed(about: &About, names: &Names) -> Mail {
        notice_mail(
            &bo(),
            ORIGIN,
            &Recipient::Account(AccountId::from("account_bo")),
            about,
            names,
            &UnsubscribeToken::presented("token_for_the_line"),
        )
    }

    fn mailed_to_lena(about: &About, names: &Names) -> Mail {
        notice_mail(
            &lena(),
            ORIGIN,
            &Recipient::Address(lena()),
            about,
            names,
            &UnsubscribeToken::presented("token_for_the_line"),
        )
    }

    #[test]
    fn every_notice_mail_ends_with_the_way_to_stop_every_mail() {
        // when: a notice for an account, and one for a bare address, are mailed
        let for_bo = mailed(&mentioned(), &known());
        let for_lena = mailed_to_lena(&the_draft_shared(None, false), &known());

        // then: both end with the way to stop every mail, in the text and in the HTML
        for mail in [&for_bo, &for_lena] {
            assert!(mail.body.ends_with(NO_MORE));
            assert!(
                mail.html
                    .contains("href=\"https://weaveling.example/unsubscribe#token_for_the_line\"")
            );
            // and: both let a mail program unsubscribe with one click
            assert_eq!(
                mail.unsubscribe_link.as_deref(),
                Some(
                    "https://weaveling.example/api/notifications/unsubscribe\
                     ?token=token_for_the_line"
                )
            );
        }
    }

    #[test]
    fn a_mention_s_mail_says_who_mentioned_one_where_and_leads_to_the_comment() {
        // when: ada's mention of bo in the loom is mailed
        let mail = mailed(&mentioned(), &known());

        // then: it says who mentioned bo where, and leads to the comment and to the settings
        assert_eq!(mail.to, "bo@example.org");
        assert_eq!(mail.subject, "Ada Lovelace mentioned you in The Loom");
        assert_eq!(
            mail.body,
            format!(
                "Ada Lovelace mentioned you\n\n\
                 Ada Lovelace mentioned you in a comment in The Loom.\n\n\
                 Open the comment:\nhttps://weaveling.example/projects/project_1/feedback/feedback_1\n\n\
                 --\n{SETTINGS}{NO_MORE}"
            )
        );
    }

    #[test]
    fn a_guest_s_mention_signs_them_in_once_at_the_comment_and_says_how_to_stop_such_mails() {
        // when: ada's mention of lena, a guest, on the copy she joined is mailed to her address
        let mail = mailed_to_lena(
            &About::GuestMentioned {
                project: ProjectLink::from("project_1"),
                feedback: FeedbackLink::from("feedback_1"),
                subject_name: "Chapters 1–3".to_owned(),
                token: "guest_lena.secret".to_owned(),
                by: Some(AccountId::from("account_ada")),
            },
            &known(),
        );

        // then: it says who mentioned her on which copy, leads to the comment through the one-time link,
        // and says how long it works and how to stop such mails
        assert_eq!(mail.to, "lena@example.org");
        assert_eq!(mail.subject, "Ada Lovelace mentioned you in Chapters 1–3");
        assert_eq!(
            mail.body,
            format!(
                "Ada Lovelace mentioned you\n\n\
                 Ada Lovelace mentioned you in a comment on Chapters 1–3.\n\n\
                 Open the comment:\nhttps://weaveling.example/guest/sign-in?feedback=feedback_1#guest_lena.secret\n\n\
                 The link signs you in once, within seven days. After that, your own link still brings you back.\n\n\
                 --\nYou get this mail because you asked to be told by mail when someone mentions you. \
                 To stop these mails, follow the link, open the menu under your name and turn off \"Mail me when I am mentioned\".\n\n\
                 {NO_MORE}"
            )
        );
    }

    #[test]
    fn an_invitation_into_the_instance_tells_a_bare_address_who_invites_and_why_it_got_the_mail() {
        // when: ada's invitation of lena into the instance is mailed
        let mail = mailed_to_lena(
            &About::Invited {
                into: InvitedInto::Instance,
                invitation: InvitationLink::from("invitation_1"),
                token: "token_for_lena".to_owned(),
                by: Some(AccountId::from("account_ada")),
            },
            &known(),
        );

        // then: it says who invites her to sign up, leads to the link, and says why she got it
        assert_eq!(mail.subject, "You are invited to Weaveling");
        assert_eq!(
            mail.body,
            format!(
                "Ada Lovelace invites you to Weaveling\n\n\
                 Ada Lovelace invites you to sign up to the Weaveling instance at weaveling.example.\n\n\
                 Sign up:\nhttps://weaveling.example/invitation#token_for_lena\n\n\
                 The link works for seven days. If you did not expect this, you can ignore this mail.\n\n\
                 --\nYou get this mail because Ada Lovelace typed your address.\n\n{NO_MORE}"
            )
        );
    }

    #[test]
    fn an_invitation_into_a_project_tells_an_account_as_what_and_ends_with_its_settings() {
        // when: an invitation of bo into the loom as an author, by someone not known, is mailed
        let mail = mailed(
            &About::Invited {
                into: InvitedInto::Project {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                },
                invitation: InvitationLink::from("invitation_1"),
                token: "token_for_bo".to_owned(),
                by: None,
            },
            &known(),
        );

        // then: it says into which project as what, leads to the link, and ends with the settings
        assert_eq!(mail.subject, "You are invited to The Loom");
        assert_eq!(
            mail.body,
            format!(
                "Work on The Loom as an author\n\n\
                 You are invited to work on The Loom as an author, on the Weaveling instance at weaveling.example.\n\n\
                 Join The Loom:\nhttps://weaveling.example/invitation#token_for_bo\n\n\
                 The link works for seven days. If you did not expect this, you can ignore this mail.\n\n\
                 --\n{SETTINGS}{NO_MORE}"
            )
        );
    }

    #[test]
    fn a_mention_of_an_account_reading_as_a_guest_leads_to_the_comment_in_the_copy_shared_with_it()
    {
        // given: ada's mention of bo in the loom, which bo reads as a guest in a copy shared with it
        let mention = About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
        };

        // when: it is mailed
        let mail = mailed(&mention, &known());

        // then: it leads to the comment in the copy, not in the project
        assert!(mail.body.contains(
            "Open the comment:\nhttps://weaveling.example/shared-with-you/reading-copy/copy_1?feedback=feedback_1\n"
        ));
    }

    #[test]
    fn a_changed_role_s_mail_says_who_changed_it_and_leads_to_the_project() {
        // when: ada making bo an author of the loom is mailed
        let mail = mailed(&made_an_author(Some("account_ada")), &known());

        // then: it says the new role and who gave it, and leads to the project
        assert_eq!(mail.subject, "You are now an author of The Loom");
        assert!(mail.body.starts_with(
            "You are now an author of The Loom\n\n\
             Ada Lovelace made you an author of The Loom.\n\n\
             Open the project:\nhttps://weaveling.example/projects/project_1/write\n\n"
        ));
    }

    #[test]
    fn a_mail_names_someone_and_a_project_where_neither_is_known() {
        // given: nobody and no project known by name
        let unknown = Names::default();

        // when: a mention and a changed role are mailed
        let mention = mailed(&mentioned(), &unknown);
        let role = mailed(&made_an_author(Some("account_ada")), &unknown);

        // then: they speak of someone and of a project
        assert_eq!(mention.subject, "Someone mentioned you in a project");
        assert!(mention.body.starts_with(
            "Someone mentioned you\n\nSomeone mentioned you in a comment in a project."
        ));
        assert!(
            role.body
                .starts_with("You are now an author of a project\n\nOpen the project:")
        );
    }

    #[test]
    fn a_role_changed_by_nobody_says_only_the_new_role() {
        // when: a role changed by the system is mailed
        let mail = mailed(&made_an_author(None), &known());

        // then: it names nobody
        assert!(
            mail.body
                .starts_with("You are now an author of The Loom\n\nOpen the project:")
        );
    }

    #[test]
    fn an_invitation_s_mail_tells_who_shares_what_until_when_and_leads_to_the_link_and_to_forgetting()
     {
        // when: ada's invitation to the loom's draft is mailed to lena's bare address
        let mail = mailed_to_lena(&the_draft_shared(Some("account_ada"), false), &known());

        // then: it tells who shares which work's copy, until when, and leads to the link
        assert_eq!(
            mail.subject,
            "Ada Lovelace invites you to read \u{201c}The Loom \u{b7} Draft for the writing group\u{201d}"
        );
        assert_eq!(
            mail.body,
            format!(
                "Ada Lovelace shares a reading copy with you\n\n  \
                 The Loom \u{b7} Draft for the writing group\n  Open until 17 December 2026\n\n\
                 Read it on the Weaveling instance at weaveling.example and comment on any passage.\n\n\
                 Start reading:\nhttps://weaveling.example/shared/token\n\n\
                 This link is for you alone. Only one person can join through it, so please don't pass it on.\n\n\
                 You need no account. You give your name when you join.\n\n\
                 --\nYou get this mail because Ada Lovelace typed your address.\n\n\
                 Forget this invitation and my address:\nhttps://weaveling.example/guest/forget#forget_token\n\n\
                 {NO_MORE}"
            )
        );
        // and: no word of a password, as the link asks none
        assert!(!mail.body.contains("password"));
    }

    #[test]
    fn a_link_asking_a_password_has_its_mail_say_one_comes_from_whoever_invites() {
        // when: a link asking a password is mailed
        let mail = mailed_to_lena(&the_draft_shared(Some("account_ada"), true), &known());

        // then: the mail says one is needed, given by ada separately, never in the mail
        assert!(mail.body.contains(
            "You need a password to join. Ada Lovelace gives it to you separately, by mail, by message or in person. \
             It is never part of this mail. If you don't have it yet, ask Ada Lovelace.\n\nStart reading:"
        ));
    }

    #[test]
    fn an_invitation_s_mail_names_no_one_and_no_work_where_none_is_known() {
        // when: an invitation by nobody known, to a work not known by name, is mailed asking a password
        let mail = mailed_to_lena(&the_draft_shared(None, true), &Names::default());

        // then: it speaks of whoever invited lena, and of the copy alone
        assert_eq!(
            mail.subject,
            "You are invited to read \u{201c}Draft for the writing group\u{201d}"
        );
        assert!(
            mail.body.starts_with(
                "A reading copy is shared with you\n\n  Draft for the writing group\n"
            )
        );
        assert!(
            mail.body
                .contains("Whoever invited you gives it to you separately")
        );
        assert!(mail.body.contains("ask whoever invited you."));
        assert!(
            mail.body
                .contains("You get this mail because whoever invited you typed your address.")
        );
    }

    #[test]
    fn an_invitation_s_mail_to_an_account_ends_with_the_way_to_its_settings() {
        // when: ada's invitation is mailed to bo's account, which chose to hear of it by mail
        let mail = mailed(&the_draft_shared(Some("account_ada"), false), &known());

        // then: its foot leads to bo's settings, to forgetting, and to stopping every mail
        assert!(mail.body.ends_with(&format!(
            "please don't pass it on.\n\n--\n{SETTINGS}\
             Forget this invitation and my address:\nhttps://weaveling.example/guest/forget#forget_token\n\n\
             {NO_MORE}"
        )));
        // and: does not tell bo that no account is needed
        assert!(!mail.body.contains("You need no account"));
    }
}
