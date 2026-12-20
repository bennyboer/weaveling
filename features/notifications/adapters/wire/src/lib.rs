use notifications_contract::{AboutDTO, GuestGiverDTO, InvitedIntoDTO, SharedDTO};
use notifications_core::{About, InvitedInto, Sharable, Undelivered};

/// What a notice is about, as it is told on the wire: in the bell's list and in what is published.
/// It never tells the one-time token a mentioned guest signs in with.
pub fn to_about_dto(about: &About) -> AboutDTO {
    match about {
        About::RoleChanged { project, role, by } => AboutDTO::RoleChanged {
            project: project.to_string(),
            role: role.name().to_owned(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::Replied {
            project,
            thread,
            submission,
            by,
            by_a_guest,
            as_guest_in,
        } => AboutDTO::Replied {
            project: project.to_string(),
            feedback: thread.to_string(),
            submission: submission.to_string(),
            by: by.as_ref().map(ToString::to_string),
            by_a_guest: by_a_guest.as_ref().map(|guest| GuestGiverDTO {
                name: guest.name.clone(),
            }),
            subject: as_guest_in.as_ref().map(|shared| match shared {
                Sharable::ReadingCopy(copy) => SharedDTO::ReadingCopy(copy.to_string()),
            }),
        },
        About::FeedbackGiven {
            project,
            on: Sharable::ReadingCopy(copy),
            submission,
            comments,
            remarks,
            by,
            by_a_guest,
        } => AboutDTO::FeedbackGiven {
            project: project.to_string(),
            subject: SharedDTO::ReadingCopy(copy.to_string()),
            submission: submission.to_string(),
            comments: *comments,
            remarks: *remarks,
            by: by.as_ref().map(ToString::to_string),
            by_a_guest: by_a_guest.as_ref().map(|guest| GuestGiverDTO {
                name: guest.name.clone(),
            }),
        },
        About::Mentioned {
            project,
            feedback,
            by,
            as_guest_in,
            ..
        } => AboutDTO::Mentioned {
            project: project.to_string(),
            feedback: feedback.to_string(),
            by: by.to_string(),
            subject: as_guest_in.as_ref().map(|shared| match shared {
                Sharable::ReadingCopy(copy) => SharedDTO::ReadingCopy(copy.to_string()),
            }),
        },
        About::GuestMentioned {
            project,
            feedback,
            subject_name,
            by,
            ..
        } => AboutDTO::GuestMentioned {
            project: project.to_string(),
            feedback: feedback.to_string(),
            subject_name: subject_name.clone(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::SharedWithYou {
            project,
            shared,
            invitation,
            token,
            by,
            ..
        } => AboutDTO::SharedWithYou {
            project: project.to_string(),
            shared: match &shared.what {
                Sharable::ReadingCopy(copy) => SharedDTO::ReadingCopy(copy.to_string()),
            },
            invitation: invitation.to_string(),
            token: token.clone(),
            by: by.as_ref().map(ToString::to_string),
        },
        About::NotDelivered { to, about } => AboutDTO::NotDelivered {
            to: match to {
                Undelivered::Address(email) => Some(email.to_string()),
                Undelivered::Account(_) => None,
            },
            to_account: match to {
                Undelivered::Account(account) => Some(account.to_string()),
                Undelivered::Address(_) => None,
            },
            about: Box::new(crate::to_about_dto(about)),
        },
        About::Invited {
            into,
            invitation,
            by,
            ..
        } => AboutDTO::Invited {
            into: match into {
                InvitedInto::Instance => InvitedIntoDTO::Instance,
                InvitedInto::Project { project, role } => InvitedIntoDTO::Project {
                    project: project.to_string(),
                    role: role.name().to_owned(),
                },
            },
            invitation: invitation.to_string(),
            by: by.as_ref().map(ToString::to_string),
        },
    }
}
