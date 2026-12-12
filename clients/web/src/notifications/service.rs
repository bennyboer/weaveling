use gloo_net::http::Request;
use notifications_contract::{
    AboutDTO, ChannelDTO, ChooseChannelsRequest, InvitedIntoDTO, NoticeDTO,
    NotificationSettingsDTO, SharedDTO, UnsubscribeLinkRequest,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::feedback::model::FeedbackId;
use crate::guests::model::Subject;
use crate::http;
use crate::http::ApiError;
use crate::members::listed::Role;
use crate::notifications::notice::{InvitedInto, News, Told, Undelivered};
use crate::notifications::settings::{Kind, Settings, Way};

const NOTIFICATIONS: &str = "/api/notifications";
const NOTICE: &str = "notice";
const IN_THE_BELL: &str = "/api/notifications?channel=bell";
const SETTINGS: &str = "/api/notifications/settings";
const SETTING: &str = "notification-setting";
const UNSUBSCRIBE: &str = "/api/notifications/unsubscribe";
const RESUBSCRIBE: &str = "/api/notifications/resubscribe";
const UNSUBSCRIBING: &str = "unsubscribing";

fn read(told: NoticeDTO) -> Result<News, ApiError> {
    let name_of = |id: &str| told.names.get(id).cloned();
    let (project, by, what) = match told.about {
        AboutDTO::RoleChanged { project, role, by } => (
            Some(project),
            by,
            Told::RoleChanged {
                role: Role::of(&role).ok_or(ApiError::Unexpected)?,
            },
        ),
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
        AboutDTO::SharedWithYou {
            project, token, by, ..
        } => (Some(project), by, Told::SharedWithYou { token }),
        AboutDTO::NotDelivered { to, about } => {
            let (project, undelivered) = crate::notifications::service::undelivered(*about)?;

            (project, None, Told::NotDelivered { to, undelivered })
        }
        AboutDTO::Invited { .. } | AboutDTO::GuestMentioned { .. } => {
            return Err(ApiError::Unexpected);
        }
    };

    Ok(News {
        noted_at: OffsetDateTime::parse(&told.noted_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        project_name: project.as_deref().and_then(name_of),
        by_name: by.as_deref().and_then(name_of),
        told: what,
        id: told.id,
        version: told.version,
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
        | AboutDTO::NotDelivered { .. } => Err(ApiError::Unexpected),
    }
}

pub async fn open() -> Result<Vec<News>, ApiError> {
    let told: Vec<NoticeDTO> =
        http::parsed(http::sent(Request::get(IN_THE_BELL)).await?, NOTICE).await?;

    told.into_iter().map(read).collect()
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
    let told: NotificationSettingsDTO =
        http::parsed(http::sent(Request::get(SETTINGS)).await?, SETTING).await?;

    Ok(Settings(
        told.settings
            .into_iter()
            .filter_map(|setting| Some((Kind::of(&setting.kind)?, way_of(setting.channels))))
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

/// Stops mail to the address behind the token.
pub async fn unsubscribe(token: &str) -> Result<(), ApiError> {
    crate::notifications::service::sent_link(UNSUBSCRIBE, token).await
}

/// Restarts mail to the address behind the token.
pub async fn resubscribe(token: &str) -> Result<(), ApiError> {
    crate::notifications::service::sent_link(RESUBSCRIBE, token).await
}

async fn sent_link(to: &str, token: &str) -> Result<(), ApiError> {
    let payload = UnsubscribeLinkRequest {
        token: token.to_owned(),
    };

    http::checked(
        http::sent_with(Request::post(to), &payload).await?,
        UNSUBSCRIBING,
    )
    .await
    .map(|_| ())
}

/// The way the channels told add up to, whatever their order.
fn way_of(told: Vec<ChannelDTO>) -> Way {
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
            assert_eq!(way_of(channels_of(way)), way);
        }
    }

    #[test]
    fn the_channels_told_make_a_way_in_any_order() {
        // expect: mail before bell is bell and mail
        assert_eq!(
            way_of(vec![ChannelDTO::Mail, ChannelDTO::Bell]),
            Way::BellAndMail
        );
    }
}
