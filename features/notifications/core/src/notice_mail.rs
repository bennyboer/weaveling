use email::EmailAddress;
use mailing::Mail;

use crate::notice::{About, Role};
use crate::notifications::Names;

/// The mail a notice goes out as, to its account's address, its links leading to the instance at `origin`.
/// It names whoever acted and the project as the bell does, and says so where neither is known by name.
/// Something shared with the account has no mail of its own here yet.
pub(crate) fn notice_mail(
    to: &EmailAddress,
    origin: &str,
    about: &About,
    names: &Names,
) -> Option<Mail> {
    let project = about
        .project()
        .and_then(|project| names.projects.get(project))
        .map(String::as_str)
        .unwrap_or("a project");
    let by = |account| names.people.get(account).map(String::as_str);

    let (subject, said, leads_to) = match about {
        About::Mentioned {
            project: link,
            feedback,
            by: who,
        } => {
            let who = by(who).unwrap_or("Someone");
            (
                format!("{who} mentioned you in {project}"),
                format!("{who} mentioned you in a comment in {project}."),
                format!("Open the comment: {origin}/projects/{link}/feedback/{feedback}"),
            )
        }
        About::RoleChanged {
            project: link,
            role,
            by: who,
        } => {
            let role = as_whom(*role);
            (
                format!("You are now {role} of {project}"),
                match who.as_ref().and_then(by) {
                    Some(who) => format!("{who} made you {role} of {project}."),
                    None => format!("You are now {role} of {project}."),
                },
                format!("Open the project: {origin}/projects/{link}/write"),
            )
        }
        About::SharedWithYou { .. } => return None,
    };

    Some(Mail {
        to: to.to_string(),
        subject,
        body: format!(
            "{said}\n\n{leads_to}\n\nYou get this mail because of your notification settings.\nChange which mails you get: {origin}/account/notifications"
        ),
    })
}

/// Whether a notice has no mail of its own here.
pub(crate) fn is_not_mailed_here(about: &About) -> bool {
    // TODO 5d: what is shared with an account is mailed from here, the guests' invitation mail moved over.
    matches!(about, About::SharedWithYou { .. })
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

    use super::*;
    use crate::notice::{
        FeedbackLink, GuestInvitationLink, ProjectLink, ReadingCopyLink, Sharable, Shared,
    };

    const ORIGIN: &str = "https://weaveling.example";

    fn bo() -> EmailAddress {
        EmailAddress::new("bo@example.org").expect("an address is fine")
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
        }
    }

    fn made_an_author(by: Option<&str>) -> About {
        About::RoleChanged {
            project: ProjectLink::from("project_1"),
            role: Role::Author,
            by: by.map(AccountId::from),
        }
    }

    fn mailed(about: &About, names: &Names) -> Mail {
        notice_mail(&bo(), ORIGIN, about, names).expect("this notice is mailed")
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
            "Ada Lovelace mentioned you in a comment in The Loom.\n\n\
             Open the comment: https://weaveling.example/projects/project_1/feedback/feedback_1\n\n\
             You get this mail because of your notification settings.\n\
             Change which mails you get: https://weaveling.example/account/notifications"
        );
    }

    #[test]
    fn a_changed_role_s_mail_says_who_changed_it_and_leads_to_the_project() {
        // when: ada making bo an author of the loom is mailed
        let mail = mailed(&made_an_author(Some("account_ada")), &known());

        // then: it says the new role and who gave it, and leads to the project
        assert_eq!(mail.subject, "You are now an author of The Loom");
        assert!(mail.body.starts_with(
            "Ada Lovelace made you an author of The Loom.\n\n\
             Open the project: https://weaveling.example/projects/project_1/write\n\n"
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
        assert!(
            mention
                .body
                .starts_with("Someone mentioned you in a comment in a project.")
        );
        assert!(role.body.starts_with("You are now an author of a project."));
    }

    #[test]
    fn a_role_changed_by_nobody_says_only_the_new_role() {
        // when: a role changed by the system is mailed
        let mail = mailed(&made_an_author(None), &known());

        // then: it names nobody
        assert!(mail.body.starts_with("You are now an author of The Loom."));
    }

    #[test]
    fn something_shared_has_no_mail_of_its_own_yet() {
        // given: something ada shared with bo
        let shared = About::SharedWithYou {
            project: ProjectLink::from("project_1"),
            shared: Shared {
                what: Sharable::ReadingCopy(ReadingCopyLink::from("reading_copy_1")),
                name: "Draft".to_owned(),
                open_until: None,
            },
            invitation: GuestInvitationLink::from("guest_invitation_1"),
            token: "token_for_bo".to_owned(),
            asks_password: false,
            by: Some(AccountId::from("account_ada")),
        };

        // then: no mail is made of it here
        assert_eq!(notice_mail(&bo(), ORIGIN, &shared, &known()), None);
    }
}
