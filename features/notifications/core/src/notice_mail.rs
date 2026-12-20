use std::sync::LazyLock;

use email::EmailAddress;
use eventsourcing::AccountId;
use mailing::{Block, Foot, Letter, Link, Mail, Passage, Said};
use speech::{Catalogue, Language};
use time::OffsetDateTime;

use crate::notice::{
    About, GuestGiver, InvitedInto, Quote, Quoted, Recipient, Role, Sharable, Shared, Undelivered,
};
use crate::notifications::Names;
use email::UnsubscribeToken;

/// The words of the mails notices go out as, in every language.
static MAIL_WORDS: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::of(&[
        (Language::English, include_str!("../mail/en.ftl")),
        (Language::German, include_str!("../mail/de.ftl")),
        (Language::Spanish, include_str!("../mail/es.ftl")),
        (Language::French, include_str!("../mail/fr.ftl")),
        (Language::Portuguese, include_str!("../mail/pt-BR.ftl")),
    ])
});

/// The mail a notice goes out as, in a language, to its recipient's address, its links leading to the instance at `origin`.
/// Every one ends with the link that stops every mail from the instance to the address.
pub(crate) fn notice_mail(
    to: &EmailAddress,
    origin: &str,
    recipient: &Recipient,
    about: &About,
    names: &Names,
    unsubscribe_token: &UnsubscribeToken,
    language: Language,
) -> Mail {
    let Told {
        subject,
        mut letter,
    } = crate::notice_mail::told(origin, recipient, about, names, language);
    letter.foot.push(Foot::WayOut {
        label: MAIL_WORDS.say(
            language,
            "unsubscribe-way-out",
            &[("host", mailing::host_of(origin))],
        ),
        link: Link::into_instance(
            origin,
            &format!("/unsubscribe#{}", unsubscribe_token.as_str()),
        ),
    });

    Mail {
        unsubscribe_link: Some(format!(
            "{origin}/api/blocks/unsubscribe?token={}",
            unsubscribe_token.as_str()
        )),
        caused_by: about.by().and_then(|by| names.people.get(by)).cloned(),
        ..letter.mail(&to.to_string(), subject, Some(origin), language)
    }
}

/// What a notice's mail tells: its subject, and the letter it is laid out as, before the way to stop every mail.
struct Told {
    subject: String,
    letter: Letter,
}

/// What every notice's mail is worded with: where its links lead, the names notifications knows,
/// the language, whom it is for, and the project and whoever acted, by name where known.
struct Wording<'a> {
    origin: &'a str,
    names: &'a Names,
    language: Language,
    recipient: &'a Recipient,
    project: String,
    by: Option<&'a AccountId>,
}

impl Wording<'_> {
    fn say(&self, message: &str, named: &[(&str, &str)]) -> String {
        MAIL_WORDS.say(self.language, message, named)
    }

    fn link(&self, path: &str) -> Link {
        Link::into_instance(self.origin, path)
    }

    /// The name of an account as notifications knows it, if it does.
    fn name_of(&self, account: Option<&AccountId>) -> Option<&str> {
        account
            .and_then(|account| self.names.people.get(account))
            .map(String::as_str)
    }

    /// The name of whoever acted, if it is known.
    fn who(&self) -> Option<&str> {
        self.name_of(self.by)
    }

    /// The name of whoever acted, or "someone" where it is not known.
    fn who_or_someone(&self) -> String {
        self.who()
            .map_or_else(|| self.say("someone", &[]), str::to_owned)
    }

    /// The name of whoever gave feedback, marked as a guest's where they gave it as one,
    /// or "someone" where no name is known.
    fn giver(&self, by_a_guest: Option<&GuestGiver>) -> String {
        let named = self
            .who()
            .map(str::to_owned)
            .or_else(|| by_a_guest.and_then(|guest| guest.name.clone()));
        match (named, by_a_guest) {
            (Some(name), Some(_)) => self.say("giver-guest", &[("name", &name)]),
            (Some(name), None) => name,
            (None, _) => self.say("someone", &[]),
        }
    }

    fn quoted(&self, quote: Option<&Quote>, by: &str) -> Option<Block> {
        quote.map(|quote| crate::notice_mail::quoted(quote, by, self.names, self.language))
    }

    /// The foot of a mail that came because of the account's settings: why, and the way to them.
    fn settings_foot(&self) -> Vec<Foot> {
        vec![
            Foot::Why(self.say("settings-why", &[])),
            self.settings_way_out(),
        ]
    }

    /// The foot of a mail that came because the account watches something: why, and the way to its settings.
    fn watching_foot(&self, why: &str) -> Vec<Foot> {
        vec![Foot::Why(self.say(why, &[])), self.settings_way_out()]
    }

    fn settings_way_out(&self) -> Foot {
        Foot::WayOut {
            label: self.say("settings-way-out", &[]),
            link: self.link("/account/notifications"),
        }
    }

    /// Why a bare address got the mail: someone typed it.
    fn typed_why(&self, by: Option<&str>) -> Foot {
        Foot::Why(match by {
            Some(by) => self.say("typed-why-by", &[("by", by)]),
            None => self.say("typed-why", &[]),
        })
    }
}

/// What a notice's mail tells, before the way to stop every mail.
/// It names whoever acted and the project as the bell does, and says so where neither is known by name.
/// An account's mail ends with the way to its settings; a bare address is told why it got the mail.
fn told(
    origin: &str,
    recipient: &Recipient,
    about: &About,
    names: &Names,
    language: Language,
) -> Told {
    let wording = Wording {
        origin,
        names,
        language,
        recipient,
        project: about
            .project()
            .and_then(|project| names.projects.get(project))
            .cloned()
            .unwrap_or_else(|| MAIL_WORDS.say(language, "unnamed-project", &[])),
        by: about.by(),
    };

    match about {
        About::Mentioned {
            project,
            feedback,
            as_guest_in,
            quote,
            ..
        } => {
            let comment = match as_guest_in {
                Some(Sharable::ReadingCopy(copy)) => {
                    format!("/shared-with-you/reading-copy/{copy}?feedback={feedback}")
                }
                None => format!("/projects/{project}/feedback/{feedback}"),
            };

            crate::notice_mail::mentioned(&wording, &comment, quote.as_ref())
        }
        About::FeedbackGiven {
            project,
            on: Sharable::ReadingCopy(copy),
            comments,
            remarks,
            by_a_guest,
            ..
        } => crate::notice_mail::feedback_given(
            &wording,
            &format!("/projects/{project}/read/{copy}"),
            Given {
                comments: *comments,
                remarks: *remarks,
            },
            by_a_guest.as_ref(),
        ),
        About::Replied {
            project,
            thread,
            by_a_guest,
            as_guest_in,
            ..
        } => {
            let the_thread = match as_guest_in {
                Some(Sharable::ReadingCopy(copy)) => {
                    format!("/shared-with-you/reading-copy/{copy}?feedback={thread}")
                }
                None => format!("/projects/{project}/feedback/{thread}"),
            };

            crate::notice_mail::replied(&wording, &the_thread, by_a_guest.as_ref())
        }
        About::RoleChanged { project, role, .. } => {
            crate::notice_mail::role_changed(&wording, *role, &format!("/projects/{project}/write"))
        }
        About::GuestMentioned {
            feedback,
            subject_name,
            token,
            quote,
            ..
        } => crate::notice_mail::guest_mentioned(
            &wording,
            subject_name,
            &format!("/guest/sign-in?feedback={feedback}#{token}"),
            quote.as_ref(),
        ),
        About::SharedWithYou {
            shared,
            token,
            forget_token,
            asks_password,
            ..
        } => crate::notice_mail::shared_with_you(
            &wording,
            &Invited {
                by: wording.who(),
                work: about
                    .project()
                    .and_then(|project| names.projects.get(project))
                    .map(String::as_str),
                shared,
                asks_password: *asks_password,
            },
            token,
            forget_token.as_deref(),
        ),
        About::Invited { into, token, .. } => crate::notice_mail::invited(&wording, into, token),
        About::NotDelivered { to, .. } => crate::notice_mail::not_delivered(&wording, to),
    }
}

/// How much a submission of feedback held: its comments and its remarks.
struct Given {
    comments: u32,
    remarks: u32,
}

fn mentioned(wording: &Wording, comment: &str, quote: Option<&Quote>) -> Told {
    let who = wording.who_or_someone();
    let named = [("by", who.as_str()), ("project", wording.project.as_str())];

    Told {
        subject: wording.say("mentioned-subject", &named),
        letter: Letter {
            heading: wording.say("mentioned-heading", &named),
            blocks: [Block::Text(wording.say("mentioned-told", &named))]
                .into_iter()
                .chain(wording.quoted(quote, &who))
                .chain([Block::Button {
                    label: wording.say("open-comment", &[]),
                    link: wording.link(comment),
                }])
                .collect(),
            foot: wording.settings_foot(),
        },
    }
}

fn feedback_given(
    wording: &Wording,
    copy: &str,
    given: Given,
    by_a_guest: Option<&GuestGiver>,
) -> Told {
    let who = wording.giver(by_a_guest);
    let counted = |one: &str, many: &str, count: u32| match count {
        1 => wording.say(one, &[]),
        _ => wording.say(many, &[("count", &count.to_string())]),
    };
    let comments = || counted("given-comment", "given-comments", given.comments);
    let remarks = || counted("given-remark", "given-remarks", given.remarks);
    let told = match (given.comments, given.remarks) {
        (_, 0) => comments(),
        (0, _) => remarks(),
        _ => wording.say(
            "given-both",
            &[("comments", &comments()), ("remarks", &remarks())],
        ),
    };
    let named = [
        ("by", who.as_str()),
        ("given", told.as_str()),
        ("project", wording.project.as_str()),
    ];

    Told {
        subject: wording.say("feedback-given-subject", &named),
        letter: Letter {
            heading: wording.say("feedback-given-heading", &named),
            blocks: vec![
                Block::Text(wording.say("feedback-given-told", &named)),
                Block::Button {
                    label: wording.say("open-feedback", &[]),
                    link: wording.link(copy),
                },
            ],
            foot: wording.watching_foot("feedback-given-why"),
        },
    }
}

fn replied(wording: &Wording, thread: &str, by_a_guest: Option<&GuestGiver>) -> Told {
    let who = wording.giver(by_a_guest);
    let named = [("by", who.as_str()), ("project", wording.project.as_str())];

    Told {
        subject: wording.say("replied-subject", &named),
        letter: Letter {
            heading: wording.say("replied-heading", &named),
            blocks: vec![
                Block::Text(wording.say("replied-told", &named)),
                Block::Button {
                    label: wording.say("open-thread", &[]),
                    link: wording.link(thread),
                },
            ],
            foot: wording.watching_foot("replied-why"),
        },
    }
}

fn role_changed(wording: &Wording, role: Role, project: &str) -> Told {
    let role = wording.say("role", &[("role", role.name())]);
    let in_project = wording.project.as_str();
    let told_by = wording.who().map(|who| {
        Block::Text(wording.say(
            "role-told-by",
            &[("by", who), ("role", &role), ("project", in_project)],
        ))
    });
    let now = wording.say("role-now", &[("role", &role), ("project", in_project)]);

    Told {
        subject: now.clone(),
        letter: Letter {
            heading: now,
            blocks: told_by
                .into_iter()
                .chain([Block::Button {
                    label: wording.say("open-project", &[]),
                    link: wording.link(project),
                }])
                .collect(),
            foot: wording.settings_foot(),
        },
    }
}

fn guest_mentioned(
    wording: &Wording,
    subject_name: &str,
    sign_in: &str,
    quote: Option<&Quote>,
) -> Told {
    let who = wording.who_or_someone();
    let named = [("by", who.as_str()), ("name", subject_name)];

    Told {
        subject: wording.say("guest-mentioned-subject", &named),
        letter: Letter {
            heading: wording.say("mentioned-heading", &named),
            blocks: [Block::Text(wording.say("guest-mentioned-told", &named))]
                .into_iter()
                .chain(wording.quoted(quote, &who))
                .chain([
                    Block::Button {
                        label: wording.say("open-comment", &[]),
                        link: wording.link(sign_in),
                    },
                    Block::Note(wording.say("guest-mentioned-note", &[])),
                ])
                .collect(),
            foot: vec![Foot::Why(wording.say("guest-mentioned-why", &[]))],
        },
    }
}

fn shared_with_you(
    wording: &Wording,
    invited: &Invited,
    token: &str,
    forget_token: Option<&str>,
) -> Told {
    let mut letter =
        crate::notice_mail::invitation(wording.origin, token, invited, wording.language);
    let forget = forget_token.map(|forget_token| Foot::WayOut {
        label: wording.say("forget-way-out", &[]),
        link: wording.link(&format!("/guest/forget#{forget_token}")),
    });
    letter.foot = match wording.recipient {
        Recipient::Account(_) => wording.settings_foot().into_iter().chain(forget).collect(),
        Recipient::Address { .. } => {
            letter
                .blocks
                .push(Block::Text(wording.say("shared-no-account", &[])));
            [wording.typed_why(invited.by)]
                .into_iter()
                .chain(forget)
                .collect()
        }
    };

    Told {
        subject: crate::notice_mail::invitation_subject(invited, wording.language),
        letter,
    }
}

fn invited(wording: &Wording, into: &InvitedInto, token: &str) -> Told {
    let who = wording.who();
    let host = mailing::host_of(wording.origin);
    let (subject, heading, said, label) = match into {
        InvitedInto::Instance => {
            let subject = wording.say("invited-instance-subject", &[]);
            let label = wording.say("sign-up", &[]);
            match who {
                Some(who) => (
                    subject,
                    wording.say("invited-instance-heading-by", &[("by", who)]),
                    wording.say("invited-instance-told-by", &[("by", who), ("host", host)]),
                    label,
                ),
                None => (
                    subject.clone(),
                    subject,
                    wording.say("invited-instance-told", &[("host", host)]),
                    label,
                ),
            }
        }
        InvitedInto::Project { role, .. } => {
            let role = wording.say("role", &[("role", role.name())]);
            let named = [
                ("role", role.as_str()),
                ("project", wording.project.as_str()),
                ("host", host),
            ];
            let heading = wording.say("invited-project-heading", &named);
            let label = wording.say("join-project", &named);
            match who {
                Some(who) => {
                    let named = [named.as_slice(), &[("by", who)]].concat();
                    (
                        wording.say("invited-project-subject-by", &named),
                        heading,
                        wording.say("invited-project-told-by", &named),
                        label,
                    )
                }
                None => (
                    wording.say("invited-project-subject", &named),
                    heading,
                    wording.say("invited-project-told", &named),
                    label,
                ),
            }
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
                    link: wording.link(&format!("/invitation#{token}")),
                },
                Block::Note(wording.say("invited-note", &[])),
            ],
            foot: match wording.recipient {
                Recipient::Account(_) => wording.settings_foot(),
                Recipient::Address { .. } => vec![wording.typed_why(who)],
            },
        },
    }
}

fn not_delivered(wording: &Wording, undelivered: &Undelivered) -> Told {
    let to = match undelivered {
        Undelivered::Address(email) => email.as_str(),
        Undelivered::Account(account) => wording.name_of(Some(account)).unwrap_or_default(),
    };
    let named = [("to", to), ("project", wording.project.as_str())];

    Told {
        subject: wording.say("not-delivered-subject", &named),
        letter: Letter {
            heading: wording.say("not-delivered-heading", &[]),
            blocks: vec![
                Block::Text(wording.say("not-delivered-told", &named)),
                Block::Button {
                    label: wording.say("open-weaveling", &[]),
                    link: wording.link("/"),
                },
            ],
            foot: wording.settings_foot(),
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

fn invitation_subject(invited: &Invited, language: Language) -> String {
    let name = &invited.shared.name;
    let named = match invited.work {
        Some(work) => format!("{work} \u{b7} {name}"),
        None => name.clone(),
    };

    match invited.by {
        Some(by) => MAIL_WORDS.say(
            language,
            "shared-subject-by",
            &[("by", by), ("named", &named)],
        ),
        None => MAIL_WORDS.say(language, "shared-subject", &[("named", &named)]),
    }
}

/// An invitation's letter before its foot: the work and what of it is shared, the link, and whether it asks a password.
/// It never holds the password: where the link asks one, it says whoever invites gives it separately.
fn invitation(origin: &str, token: &str, invited: &Invited, language: Language) -> Letter {
    let say = |message: &str, named: &[(&str, &str)]| MAIL_WORDS.say(language, message, named);
    let mut blocks = vec![
        Block::Item {
            above: invited.work.map(str::to_owned),
            name: invited.shared.name.clone(),
            below: invited.shared.open_until.map(|until| {
                say(
                    "shared-open-until",
                    &[("day", &crate::notice_mail::day_of(until, language))],
                )
            }),
        },
        Block::Text(say("shared-told", &[("host", mailing::host_of(origin))])),
    ];
    if invited.asks_password {
        blocks.push(Block::Note(match invited.by {
            Some(by) => say("shared-password-by", &[("by", by)]),
            None => say("shared-password", &[]),
        }));
    }
    blocks.push(Block::Button {
        label: say("start-reading", &[]),
        link: Link::into_instance(origin, &format!("/shared#{token}")),
    });
    blocks.push(Block::Note(say("shared-alone", &[])));

    Letter {
        heading: match invited.by {
            Some(by) => say("shared-heading-by", &[("by", by)]),
            None => say("shared-heading", &[]),
        },
        blocks,
        foot: Vec::new(),
    }
}

/// A mention's quote as the mail shows it: the passage under its label, then who wrote what.
/// An account mentioned is named as notifications knows it, the person mailed too;
/// a guest by the name they joined with where it is known, and anyone else as a guest.
fn quoted(quote: &Quote, by: &str, names: &Names, language: Language) -> Block {
    let a_guest = || MAIL_WORDS.say(language, "quote-a-guest", &[]);

    Block::Quote {
        passage: quote.passage.as_ref().map(|text| Passage {
            label: MAIL_WORDS.say(language, "quote-on-passage", &[]),
            text: text.clone(),
        }),
        by: by.to_owned(),
        said: quote
            .said
            .iter()
            .map(|stretch| match stretch {
                Quoted::Text(text) => Said::Text(text.clone()),
                Quoted::Account(account) => {
                    Said::Mention(names.people.get(account).cloned().unwrap_or_else(a_guest))
                }
                Quoted::Guest(name) => Said::Mention(name.clone().unwrap_or_else(a_guest)),
            })
            .collect(),
    }
}

/// A day as a language writes it, its month by name.
fn day_of(moment: OffsetDateTime, language: Language) -> String {
    let month = MAIL_WORDS.say(
        language,
        &format!("month-{}", u8::from(moment.month())),
        &[],
    );

    MAIL_WORDS.say(
        language,
        "day",
        &[
            ("day", &moment.day().to_string()),
            ("month", &month),
            ("year", &moment.year().to_string()),
        ],
    )
}

#[cfg(test)]
mod tests {

    use time::{Date, Month};

    use super::*;
    use crate::notice::{
        FeedbackLink, GuestInvitationLink, GuestLink, InvitationLink, ProjectLink, Quote, Quoted,
        ReadingCopyLink, Role, Sharable, SubmissionLink,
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
            quote: None,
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
            forget_token: Some("forget_token".to_owned()),
            asks_password,
            by: by.map(AccountId::from),
            for_account: false,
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
            Language::English,
        )
    }

    fn mailed_to_lena(about: &About, names: &Names) -> Mail {
        mailed_to_lena_in(about, names, Language::English)
    }

    fn mailed_to_lena_in(about: &About, names: &Names, language: Language) -> Mail {
        notice_mail(
            &lena(),
            ORIGIN,
            &Recipient::Address {
                email: lena(),
                language,
            },
            about,
            names,
            &UnsubscribeToken::presented("token_for_the_line"),
            language,
        )
    }

    #[test]
    fn a_notice_mail_tells_who_caused_it_where_they_are_known_by_name() {
        // when: ada's mention is mailed, and a role changed by nobody known
        let mention = mailed(&mentioned(), &known());
        let role = mailed(&made_an_author(Some("account_otto")), &known());
        let unchanged = mailed(&made_an_author(None), &known());

        // then: only the mention tells it was caused by ada
        assert_eq!(mention.caused_by.as_deref(), Some("Ada Lovelace"));
        assert_eq!(role.caused_by, None);
        assert_eq!(unchanged.caused_by, None);
    }

    #[test]
    fn every_language_says_what_english_says_in_the_mails() {
        // expect: the mails' words are alike in every language
        assert_eq!(MAIL_WORDS.unalike(), Vec::<String>::new());
    }

    #[test]
    fn an_invitation_goes_out_in_the_language_asked_for_its_day_written_as_that_language_writes_it()
    {
        // when: ada's invitation to the loom's draft is mailed to lena's bare address in German
        let mail = mailed_to_lena_in(
            &the_draft_shared(Some("account_ada"), false),
            &known(),
            Language::German,
        );

        // then: it says all in German, the day with its month by name
        assert_eq!(
            mail.subject,
            "Ada Lovelace lädt dich ein, \u{201e}The Loom \u{b7} Draft for the writing group\u{201c} zu lesen"
        );
        assert!(mail.body.starts_with(
            "Ada Lovelace teilt ein Leseexemplar mit dir\n\n  \
             The Loom \u{b7} Draft for the writing group\n  Offen bis zum 17. Dezember 2026\n\n\
             Lies es auf der Weaveling-Instanz unter weaveling.example und kommentiere jede Stelle.\n\n\
             Jetzt lesen:\nhttps://weaveling.example/shared#token\n\n"
        ));
        assert!(mail.body.ends_with(
            "Keine Mails mehr von weaveling.example:\n\
             https://weaveling.example/unsubscribe#token_for_the_line"
        ));
        assert!(mail.html.contains("<html lang=\"de\">"));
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
                    "https://weaveling.example/api/blocks/unsubscribe\
                     ?token=token_for_the_line"
                )
            );
        }
    }

    #[test]
    fn the_mail_for_a_mention_says_who_mentioned_one_where_and_leads_to_the_comment() {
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
    fn the_mail_for_feedback_given_counts_what_was_left_says_why_and_leads_to_the_copy() {
        // given: ada's submission on a copy of the loom, one comment and two remarks
        let about = About::FeedbackGiven {
            project: ProjectLink::from("project_1"),
            on: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            submission: SubmissionLink::from("submission_1"),
            comments: 1,
            remarks: 2,
            by: Some(AccountId::from("account_ada")),
            by_a_guest: None,
        };

        // when: it is mailed to bo
        let mail = mailed(&about, &known());

        // then: it counts what ada left, and leads to the copy
        assert_eq!(
            mail.subject,
            "Ada Lovelace left 1 comment and 2 remarks in The Loom"
        );
        assert!(mail.body.starts_with(
            "Ada Lovelace left feedback\n\n\
             Ada Lovelace left 1 comment and 2 remarks on a reading copy of The Loom.\n\n\
             Show the feedback:\nhttps://weaveling.example/projects/project_1/read/copy_1\n\n"
        ));
        // and: it says bo gets it for watching the copy, and how to stop
        assert!(mail.body.contains(
            "You get this mail because you watch this copy. Turn off Watching above the copy to stop."
        ));
    }

    #[test]
    fn the_mail_for_a_reply_says_who_replied_where_and_leads_to_the_thread() {
        // given: ada's reply in a thread bo watches
        let about = About::Replied {
            project: ProjectLink::from("project_1"),
            thread: FeedbackLink::from("feedback_1"),
            submission: SubmissionLink::from("submission_1"),
            by: Some(AccountId::from("account_ada")),
            by_a_guest: None,
            as_guest_in: None,
        };

        // when: it is mailed to bo
        let mail = mailed(&about, &known());

        // then: it says who replied where, and leads to the thread
        assert_eq!(mail.subject, "Ada Lovelace replied in The Loom");
        assert!(mail.body.starts_with(
            "Ada Lovelace replied\n\n\
             Ada Lovelace replied to a comment in The Loom.\n\n\
             Show the thread:\nhttps://weaveling.example/projects/project_1/feedback/feedback_1\n\n"
        ));
        // and: why bo gets it
        assert!(
            mail.body
                .contains("You get this mail because you watch this thread.")
        );
    }

    #[test]
    fn the_mail_for_feedback_given_names_one_kind_alone_where_only_that_was_left() {
        // given: a submission of three comments, by someone not known by name
        let about = About::FeedbackGiven {
            project: ProjectLink::from("project_1"),
            on: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            submission: SubmissionLink::from("submission_1"),
            comments: 3,
            remarks: 0,
            by: None,
            by_a_guest: None,
        };

        // when: it is mailed to bo
        let mail = mailed(&about, &known());

        // then: it says someone left three comments
        assert_eq!(mail.subject, "Someone left 3 comments in The Loom");
    }

    #[test]
    fn feedback_given_by_a_guest_names_them_as_one_and_someone_only_where_no_name_is_known() {
        // given: a submission by a guest going by Priya, one by ada as a guest to the project,
        // and one by a guest whose name is not known
        let given_by = |by: Option<AccountId>, name: Option<&str>| About::FeedbackGiven {
            project: ProjectLink::from("project_1"),
            on: Sharable::ReadingCopy(ReadingCopyLink::from("copy_1")),
            submission: SubmissionLink::from("submission_1"),
            comments: 1,
            remarks: 0,
            by,
            by_a_guest: Some(GuestGiver {
                name: name.map(str::to_owned),
            }),
        };

        // when: each is mailed to bo
        let by_priya = mailed(&given_by(None, Some("Priya")), &known());
        let by_ada = mailed(
            &given_by(Some(AccountId::from("account_ada")), None),
            &known(),
        );
        let by_nobody_named = mailed(&given_by(None, None), &known());

        // then: priya and ada are named as guests, and the guest whose name is not known as someone
        assert_eq!(by_priya.subject, "Priya (guest) left 1 comment in The Loom");
        assert_eq!(
            by_ada.subject,
            "Ada Lovelace (guest) left 1 comment in The Loom"
        );
        assert_eq!(
            by_nobody_named.subject,
            "Someone left 1 comment in The Loom"
        );
    }

    #[test]
    fn the_mail_for_a_reply_to_an_account_outside_the_project_leads_to_the_thread_where_it_reads_it()
     {
        // given: a reply by a guest going by Priya, in a thread bo watches in the copy shared with him
        let about = About::Replied {
            project: ProjectLink::from("project_1"),
            thread: FeedbackLink::from("feedback_1"),
            submission: SubmissionLink::from("submission_1"),
            by: None,
            by_a_guest: Some(GuestGiver {
                name: Some("Priya".to_owned()),
            }),
            as_guest_in: Some(Sharable::ReadingCopy(ReadingCopyLink::from("copy_1"))),
        };

        // when: it is mailed to bo
        let mail = mailed(&about, &known());

        // then: it names priya as a guest, and leads to the thread in the copy shared with him
        assert_eq!(mail.subject, "Priya (guest) replied in The Loom");
        assert!(mail.body.contains(
            "Show the thread:\nhttps://weaveling.example/shared-with-you/reading-copy/copy_1?feedback=feedback_1\n"
        ));
    }

    fn on_the_shuttle(said: Vec<Quoted>) -> Option<Quote> {
        Some(Quote {
            passage: Some("The shuttle flew back and forth.".to_owned()),
            said,
        })
    }

    #[test]
    fn the_mail_for_a_mention_quotes_the_passage_and_the_comment_naming_whoever_it_knows() {
        // given: ada's mention of bo on a passage, which also mentions grace, whose name is not known, and a guest
        let about = About::Mentioned {
            project: ProjectLink::from("project_1"),
            feedback: FeedbackLink::from("feedback_1"),
            by: AccountId::from("account_ada"),
            as_guest_in: None,
            quote: on_the_shuttle(vec![
                Quoted::Account(AccountId::from("account_bo")),
                Quoted::Text(" and ".to_owned()),
                Quoted::Account(AccountId::from("account_grace")),
                Quoted::Text(", ask ".to_owned()),
                Quoted::Guest(None),
                Quoted::Text("?".to_owned()),
            ]),
        };
        let mut names = known();
        names
            .people
            .insert(AccountId::from("account_bo"), "Bo Chen".to_owned());

        // when: it is mailed
        let mail = mailed(&about, &names);

        // then: it quotes the passage, then what ada said, bo by name and anyone else as a guest
        assert!(mail.body.contains(
            "Ada Lovelace mentioned you in a comment in The Loom.\n\n\
             On a passage:\n> The shuttle flew back and forth.\n\n\
             Ada Lovelace:\n> @Bo Chen and @a guest, ask @a guest?\n\n\
             Open the comment:"
        ));
    }

    #[test]
    fn a_mention_of_a_guest_quotes_them_by_the_name_they_joined_with_in_their_language() {
        // given: ada's mention of lena, a guest, quoting the passage, mailed in German
        let mail = mailed_to_lena_in(
            &About::GuestMentioned {
                guest: GuestLink::from("guest_lena"),
                project: ProjectLink::from("project_1"),
                feedback: FeedbackLink::from("feedback_1"),
                subject_name: "Kapitel 1\u{2013}3".to_owned(),
                token: "guest_lena.secret".to_owned(),
                by: Some(AccountId::from("account_ada")),
                quote: on_the_shuttle(vec![
                    Quoted::Guest(Some("Lena".to_owned())),
                    Quoted::Text(" und ".to_owned()),
                    Quoted::Guest(None),
                ]),
            },
            &known(),
            Language::German,
        );

        // then: the quote's own words are German, lena named as she joined
        assert!(mail.body.contains(
            "Zu einer Stelle:\n> The shuttle flew back and forth.\n\n\
             Ada Lovelace:\n> @Lena und @ein Gast\n\n"
        ));
    }

    #[test]
    fn a_mention_of_a_guest_signs_them_in_once_at_the_comment_and_says_how_to_stop_such_mails() {
        // when: ada's mention of lena, a guest, on the copy she joined is mailed to her address
        let mail = mailed_to_lena(
            &About::GuestMentioned {
                guest: GuestLink::from("guest_lena"),
                project: ProjectLink::from("project_1"),
                feedback: FeedbackLink::from("feedback_1"),
                subject_name: "Chapters 1–3".to_owned(),
                token: "guest_lena.secret".to_owned(),
                by: Some(AccountId::from("account_ada")),
                quote: None,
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
                for_account: false,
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
                for_account: false,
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
            quote: None,
        };

        // when: it is mailed
        let mail = mailed(&mention, &known());

        // then: it leads to the comment in the copy, not in the project
        assert!(mail.body.contains(
            "Open the comment:\nhttps://weaveling.example/shared-with-you/reading-copy/copy_1?feedback=feedback_1\n"
        ));
    }

    #[test]
    fn the_mail_for_a_changed_role_says_who_changed_it_and_leads_to_the_project() {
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
    fn the_mail_for_an_invitation_tells_who_shares_what_until_when_and_leads_to_the_link_and_to_forgetting()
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
                 Start reading:\nhttps://weaveling.example/shared#token\n\n\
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
    fn the_mail_for_an_invitation_names_no_one_and_no_work_where_none_is_known() {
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
    fn the_mail_for_an_invitation_to_an_account_ends_with_the_way_to_its_settings() {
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

    #[test]
    fn an_invitation_made_for_an_account_offers_no_forgetting() {
        // given: ada's invitation made for bo's account, which has no guest to forget
        let shared = match the_draft_shared(Some("account_ada"), false) {
            About::SharedWithYou {
                project,
                shared,
                invitation,
                token,
                asks_password,
                by,
                ..
            } => About::SharedWithYou {
                project,
                shared,
                invitation,
                token,
                forget_token: None,
                asks_password,
                by,
                for_account: false,
            },
            _ => unreachable!("the draft shared is shared"),
        };

        // when: it is mailed to bo
        let mail = mailed(&shared, &known());

        // then: its foot leads to bo's settings and to stopping every mail, and to no forgetting
        assert!(mail.body.ends_with(&format!(
            "please don't pass it on.

--
{SETTINGS}{NO_MORE}"
        )));
        assert!(!mail.body.contains("/guest/forget"));
    }
}
