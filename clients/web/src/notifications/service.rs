use notifications_contract::{
    AboutDTO, ChannelDTO, ChooseChannelsRequest, InvitedIntoDTO, NoticeDTO,
    NotificationSettingsDTO, OpenNoticesResponse, SharedDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::feedback::model::FeedbackId;
use crate::guests::model::Subject;
use crate::members::listed::Role;
use crate::notifications::notice::{GuestGiver, InvitedInto, News, Told, Undelivered};
use crate::notifications::settings::{Kind, Settings, Way};
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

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
            let (project, undelivered) = crate::notifications::service::to_undelivered(*about)?;
            let to = match (to, to_account) {
                (Some(address), None) => address,
                (None, Some(account)) => {
                    name_of(&account).unwrap_or_else(|| crate::speech::say("joined-former-account"))
                }
                _ => return Err(ApiError::Unexpected),
            };

            (project, None, Told::NotDelivered { to, undelivered })
        }
        about => crate::notifications::service::to_told(about)?,
    };

    let guest = what.by_a_guest().cloned();

    Ok(News {
        noted_at: OffsetDateTime::parse(&told.noted_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        project_name: project.as_deref().and_then(name_of),
        by_name: by
            .as_deref()
            .and_then(name_of)
            .or_else(|| guest.as_ref().and_then(|guest| guest.name.clone())),
        by_a_guest: guest.is_some(),
        by,
        told: what,
        id: told.id,
        version: told.version,
    })
}

/// What a notice tells, the project it is in, and who it is from, for all but what was not delivered.
fn to_told(about: AboutDTO) -> Result<(Option<String>, Option<String>, Told), ApiError> {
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
        | AboutDTO::Replied { .. }) => crate::notifications::service::to_feedback_told(about)?,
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

/// What a notice of feedback is on, as the notice names it.
fn to_subject(shared: SharedDTO) -> Subject {
    let SharedDTO::ReadingCopy(copy) = shared;

    Subject::ReadingCopy(ReadingCopyId::from(copy))
}

/// What a notice of feedback tells, the project it is in, and who it is from:
/// a mention, feedback given or a reply.
fn to_feedback_told(about: AboutDTO) -> Result<(Option<String>, Option<String>, Told), ApiError> {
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
                subject: subject.map(crate::notifications::service::to_subject),
            },
        ),
        AboutDTO::FeedbackGiven {
            project,
            subject: SharedDTO::ReadingCopy(copy),
            comments,
            remarks,
            by,
            by_a_guest,
            ..
        } => (
            Some(project.clone()),
            by,
            Told::FeedbackGiven {
                project,
                copy,
                comments,
                remarks,
                by_a_guest: by_a_guest.map(|guest| GuestGiver { name: guest.name }),
            },
        ),
        AboutDTO::Replied {
            project,
            feedback,
            by,
            by_a_guest,
            subject,
            ..
        } => (
            Some(project.clone()),
            by,
            Told::Replied {
                project,
                feedback: FeedbackId::from(feedback),
                subject: subject.map(crate::notifications::service::to_subject),
                by_a_guest: by_a_guest.map(|guest| GuestGiver { name: guest.name }),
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
fn to_undelivered(about: AboutDTO) -> Result<(Option<String>, Undelivered), ApiError> {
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

/// The newest of the account's open notices in the bell, and how many are open in all.
pub struct OpenNews {
    pub newest: Vec<News>,
    pub count: u64,
}

pub async fn open() -> Result<OpenNews, ApiError> {
    let told: OpenNoticesResponse = http::got(IN_THE_BELL, NOTICE).await?;

    Ok(OpenNews {
        newest: told
            .notices
            .into_iter()
            .map(crate::notifications::service::to_news)
            .collect::<Result<_, _>>()?,
        count: told.count,
    })
}

/// One of the account's open notices in the bell; not found once it is dismissed or gone.
pub async fn one(notice: &str) -> Result<News, ApiError> {
    let told: NoticeDTO =
        http::got(&format!("{NOTIFICATIONS}/{notice}?channel=bell"), NOTICE).await?;

    crate::notifications::service::to_news(told)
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
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn each_way_goes_out_as_its_channels_and_reads_back_from_them() {
        // expect: every way the dropdown offers goes out as channels and comes back the same
        for way in Way::ALL {
            assert_eq!(crate::notifications::service::to_way(channels_of(way)), way);
        }
    }

    fn replied(by: Option<&str>, by_a_guest: Option<Value>, subject: Option<Value>) -> NoticeDTO {
        serde_json::from_value(json!({
            "id": "notice_1",
            "noted_at": "2026-12-20T10:00:00Z",
            "about": {
                "kind": "replied",
                "project": "project_1",
                "feedback": "feedback_1",
                "submission": "submission_1",
                "by": by,
                "by_a_guest": by_a_guest,
                "subject": subject,
            },
            "names": { "account_ada": "Ada" },
        }))
        .expect("a notice as the server tells it")
    }

    #[test]
    fn a_reply_names_whoever_gave_it_as_a_guest_where_they_are_one() {
        // when: replies by ada, by ada as a guest, by priya, a guest going by her name, and by a guest not named are read
        let read = |dto| crate::notifications::service::to_news(dto).expect("a reply reads");
        let by_ada = read(replied(Some("account_ada"), None, None));
        let by_ada_as_a_guest = read(replied(Some("account_ada"), Some(json!({})), None));
        let by_priya = read(replied(None, Some(json!({ "name": "Priya" })), None));
        let by_nobody_named = read(replied(None, Some(json!({})), None));

        // then: each is named as it is known, and marked as a guest's where it is one
        assert_eq!(
            [&by_ada, &by_ada_as_a_guest, &by_priya, &by_nobody_named]
                .map(|news| (news.by_name.as_deref(), news.by_a_guest)),
            [
                (Some("Ada"), false),
                (Some("Ada"), true),
                (Some("Priya"), true),
                (None, true)
            ]
        );
    }

    #[test]
    fn a_reply_to_an_account_outside_the_project_tells_the_copy_shared_with_it() {
        // when: a reply told in the copy shared with the account is read
        let news = crate::notifications::service::to_news(replied(
            Some("account_ada"),
            None,
            Some(json!({ "kind": "reading-copy", "id": "copy_1" })),
        ))
        .expect("a reply reads");

        // then: it tells the copy, where the thread is read
        assert_eq!(
            news.told,
            Told::Replied {
                project: "project_1".to_owned(),
                feedback: FeedbackId::from("feedback_1".to_owned()),
                subject: Some(Subject::ReadingCopy(ReadingCopyId::from(
                    "copy_1".to_owned()
                ))),
                by_a_guest: None,
            }
        );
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
