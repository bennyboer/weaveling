use gloo_net::http::Request;
use notifications_contract::{
    AboutDTO, ChannelDTO, ChooseChannelsRequest, InvitedIntoDTO, NoticeDTO,
    NotificationSettingsDTO, SharedDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::feedback::model::FeedbackId;
use crate::guests::model::Subject;
use crate::members::listed::Role;
use crate::notifications::notice::{InvitedInto, News, Told, Undelivered};
use crate::notifications::settings::{Kind, Settings, Way};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;

const NOTIFICATIONS: &str = "/api/notifications";
const NOTICE: &str = "notice";
const IN_THE_BELL: &str = "/api/notifications?channel=bell";
const SETTINGS: &str = "/api/notifications/settings";
const SETTING: &str = "notification-setting";

fn to_news(told: NoticeDTO) -> Result<News, ApiError> {
    let name_of = |id: &str| told.names.get(id).cloned();
    let (project, by, what) = match told.about {
        AboutDTO::NotDelivered {
            to,
            to_account,
            about,
        } => {
            let (project, undelivered) = crate::notifications::service::undelivered(*about)?;
            let to = match (to, to_account) {
                (Some(address), None) => address,
                (None, Some(account)) => {
                    name_of(&account).unwrap_or_else(|| crate::speech::say("joined-former-account"))
                }
                _ => return Err(ApiError::Unexpected),
            };

            (project, None, Told::NotDelivered { to, undelivered })
        }
        about => crate::notifications::service::told_by(about)?,
    };

    Ok(News {
        noted_at: OffsetDateTime::parse(&told.noted_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        project_name: project.as_deref().and_then(name_of),
        by_name: by.as_deref().and_then(name_of),
        by,
        told: what,
        id: told.id,
        version: told.version,
    })
}

/// What a notice tells, the project it is in, and who it is from, for all but what was not delivered.
fn told_by(about: AboutDTO) -> Result<(Option<String>, Option<String>, Told), ApiError> {
    Ok(match about {
        AboutDTO::RoleChanged { project, role, by } => (
            Some(project),
            by,
            Told::RoleChanged {
                role: Role::of(&role).ok_or(ApiError::Unexpected)?,
            },
        ),
        about @ (AboutDTO::Mentioned { .. }
        | AboutDTO::FeedbackGiven { .. }
        | AboutDTO::Replied { .. }) => crate::notifications::service::told_of_feedback(about)?,
        AboutDTO::SharedWithYou {
            project, token, by, ..
        } => (
            Some(project.clone()),
            by,
            Told::SharedWithYou { project, token },
        ),
        AboutDTO::Invited { .. }
        | AboutDTO::GuestMentioned { .. }
        | AboutDTO::NotDelivered { .. } => return Err(ApiError::Unexpected),
    })
}

/// What a notice of feedback tells, the project it is in, and who it is from:
/// a mention, feedback given or a reply.
fn told_of_feedback(about: AboutDTO) -> Result<(Option<String>, Option<String>, Told), ApiError> {
    Ok(match about {
        AboutDTO::Mentioned {
            project,
            feedback,
            by,
            subject,
        } => (
            Some(project.clone()),
            Some(by),
            Told::Mentioned {
                project,
                feedback: FeedbackId::from(feedback),
                subject: subject.map(|SharedDTO::ReadingCopy(copy)| Subject::ReadingCopy(copy)),
            },
        ),
        AboutDTO::FeedbackGiven {
            project,
            subject: SharedDTO::ReadingCopy(copy),
            comments,
            remarks,
            by,
            ..
        } => (
            Some(project.clone()),
            by,
            Told::FeedbackGiven {
                project,
                copy,
                comments,
                remarks,
            },
        ),
        AboutDTO::Replied {
            project,
            feedback,
            by,
            ..
        } => (
            Some(project.clone()),
            by,
            Told::Replied {
                project,
                feedback: FeedbackId::from(feedback),
            },
        ),
        AboutDTO::RoleChanged { .. }
        | AboutDTO::SharedWithYou { .. }
        | AboutDTO::Invited { .. }
        | AboutDTO::GuestMentioned { .. }
        | AboutDTO::NotDelivered { .. } => return Err(ApiError::Unexpected),
    })
}

/// What a notice that could not be delivered was about, and the project it was in, if any.
fn undelivered(about: AboutDTO) -> Result<(Option<String>, Undelivered), ApiError> {
    match about {
        AboutDTO::SharedWithYou {
            project,
            shared: SharedDTO::ReadingCopy(copy),
            ..
        } => Ok((
            Some(project.clone()),
            Undelivered::SharedWithYou { project, copy },
        )),
        AboutDTO::Invited {
            into: InvitedIntoDTO::Instance,
            ..
        } => Ok((None, Undelivered::Invited(InvitedInto::Instance))),
        AboutDTO::Invited {
            into: InvitedIntoDTO::Project { project, .. },
            ..
        } => Ok((
            Some(project.clone()),
            Undelivered::Invited(InvitedInto::Project { project }),
        )),
        AboutDTO::RoleChanged { .. }
        | AboutDTO::Mentioned { .. }
        | AboutDTO::GuestMentioned { .. }
        | AboutDTO::FeedbackGiven { .. }
        | AboutDTO::Replied { .. }
        | AboutDTO::NotDelivered { .. } => Err(ApiError::Unexpected),
    }
}

pub async fn open() -> Result<Vec<News>, ApiError> {
    let told: Vec<NoticeDTO> = http::got(IN_THE_BELL, NOTICE).await?;

    told.into_iter()
        .map(crate::notifications::service::to_news)
        .collect()
}

pub async fn dismiss(notice: &str, on: u64) -> Result<(), ApiError> {
    http::checked(
        http::sent(http::made_on(
            Request::post(&format!("{NOTIFICATIONS}/{notice}/dismissed")),
            on,
        ))
        .await?,
        NOTICE,
    )
    .await
    .map(|_| ())
}

/// The way the account hears of each kind of notice.
pub async fn settings() -> Result<Settings, ApiError> {
    let told: NotificationSettingsDTO = http::got(SETTINGS, SETTING).await?;

    Ok(Settings(
        told.settings
            .into_iter()
            .filter_map(|setting| {
                Some((
                    Kind::of(&setting.kind)?,
                    crate::notifications::service::to_way(setting.channels),
                ))
            })
            .collect(),
    ))
}

/// Keeps the way the account hears of one kind of notice from now on.
pub async fn choose_way(kind: Kind, way: Way) -> Result<(), ApiError> {
    let payload = ChooseChannelsRequest {
        channels: channels_of(way),
    };

    http::checked(
        http::sent_with(
            Request::put(&format!("{SETTINGS}/{}", kind.named())),
            &payload,
        )
        .await?,
        SETTING,
    )
    .await
    .map(|_| ())
}

/// The way the channels told add up to, whatever their order.
fn to_way(told: Vec<ChannelDTO>) -> Way {
    let bell = told.contains(&ChannelDTO::Bell);
    let mail = told.contains(&ChannelDTO::Mail);

    match (bell, mail) {
        (true, true) => Way::BellAndMail,
        (true, false) => Way::Bell,
        (false, true) => Way::Mail,
        (false, false) => Way::Nothing,
    }
}

fn channels_of(way: Way) -> Vec<ChannelDTO> {
    match way {
        Way::Bell => vec![ChannelDTO::Bell],
        Way::Mail => vec![ChannelDTO::Mail],
        Way::BellAndMail => vec![ChannelDTO::Bell, ChannelDTO::Mail],
        Way::Nothing => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_way_goes_out_as_its_channels_and_reads_back_from_them() {
        // expect: every way the dropdown offers goes out as channels and comes back the same
        for way in Way::ALL {
            assert_eq!(crate::notifications::service::to_way(channels_of(way)), way);
        }
    }

    #[test]
    fn the_channels_told_make_a_way_in_any_order() {
        // expect: mail before bell is bell and mail
        assert_eq!(
            crate::notifications::service::to_way(vec![ChannelDTO::Mail, ChannelDTO::Bell]),
            Way::BellAndMail
        );
    }
}
