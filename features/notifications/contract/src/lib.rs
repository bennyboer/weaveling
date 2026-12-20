use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const NOTED: &str = "notice.noted";
pub const DISMISSED: &str = "notice.dismissed";
pub const DELIVERED: &str = "notice.delivered";
pub const NOT_DELIVERED: &str = "notice.not-delivered";
pub const EVERY_NOTICE: &str = "notice.#";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum NoticeEventDTO {
    /// A notice noted for an account, or for a bare address, whose address never goes out.
    #[serde(rename = "NOTED")]
    Noted {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
        about: AboutDTO,
    },
    #[serde(rename = "DISMISSED")]
    Dismissed,
    /// The notice went out by a channel, such as its mail being sent.
    #[serde(rename = "DELIVERED")]
    Delivered { channel: ChannelDTO },
    /// The notice could not go out by a channel.
    #[serde(rename = "NOT_DELIVERED")]
    NotDelivered { channel: ChannelDTO },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct NoticeDTO {
    pub id: String,
    #[serde(default)]
    pub version: u64,
    pub noted_at: String,
    pub about: AboutDTO,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AboutDTO {
    RoleChanged {
        project: String,
        role: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// Someone mentioned the account in a piece of feedback, given or replied, in a project.
    /// For an account outside the project, the subject shared with it that it joined as itself, where it reads the piece.
    Mentioned {
        project: String,
        feedback: String,
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subject: Option<SharedDTO>,
    },
    /// Someone mentioned a guest without an account in a piece of feedback on what they joined, named as it was then.
    /// It is only ever mailed to the guest's address; the one-time token it carries is never told.
    GuestMentioned {
        project: String,
        feedback: String,
        subject_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// An owner or an author shares a subject of a project with the account, by a link made for its address;
    /// the link's token opens the joining page, and only this account is told it.
    SharedWithYou {
        project: String,
        /// What is shared, where its links are.
        shared: SharedDTO,
        invitation: String,
        token: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
    /// A notice for someone else, about what the account did, could not be delivered to them;
    /// only the account is told, so it can reach them another way. `to` is where it was to go, such as an address.
    /// `to` is the address it was to go to; `to_account` the account it was for, picked by its name,
    /// whose name is told among the notice's names, never its address.
    NotDelivered {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_account: Option<String>,
        about: Box<AboutDTO>,
    },
    /// Someone left feedback on something the account watches, a reading copy of a project:
    /// one submission of theirs, counting its comments and remarks there.
    FeedbackGiven {
        project: String,
        /// What it was left on.
        subject: SharedDTO,
        submission: String,
        comments: u32,
        remarks: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_a_guest: Option<GuestGiverDTO>,
    },
    /// Someone replied in a thread the account watches, a comment of a project it wrote or replied to:
    /// one reply of theirs, leading to the thread.
    /// For an account outside the project, the subject shared with it that it joined as itself, where it reads the thread.
    Replied {
        project: String,
        /// The comment the thread replies to.
        feedback: String,
        submission: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_a_guest: Option<GuestGiverDTO>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subject: Option<SharedDTO>,
    },
    /// The account's address was invited into the instance or into a project.
    /// It is only ever mailed, so the bell shows it only inside a notice that it could not be delivered.
    Invited {
        into: InvitedIntoDTO,
        invitation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<String>,
    },
}

/// Whoever gave feedback as a guest to its project: a guest without an account by the name they went by as they gave it,
/// where it is known; an account outside the project by none, as `by` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestGiverDTO {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// What an invitation is into, written as its kind: the instance, or a project as which role.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InvitedIntoDTO {
    Instance,
    Project { project: String, role: String },
}

/// What is shared with an account, written as its kind beside its id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum SharedDTO {
    ReadingCopy(String),
}

/// How an account hears of notices: a setting for each kind of notice.
/// A client leaves out a kind it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct NotificationSettingsDTO {
    pub settings: Vec<NotificationSettingDTO>,
}

/// The channels one kind of notice reaches an account by, the kind named as [`kind`] names it.
/// A kind reached by no channel is not told at all.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct NotificationSettingDTO {
    pub kind: String,
    pub channels: Vec<ChannelDTO>,
}

/// A channel a notice reaches an account by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ChannelDTO {
    Bell,
    Mail,
}

/// The newest of one's open notices, as `GET /api/notifications` answers them, and how many are open in all.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct OpenNoticesResponse {
    pub notices: Vec<NoticeDTO>,
    pub count: u64,
}

/// Which open notices are asked for: those that reach the account by a channel, `?channel=bell`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct OpenNoticesQuery {
    pub channel: ChannelDTO,
}

/// The channels chosen for one kind of notice, the kind named in the path; none to be told it no more.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ChooseChannelsRequest {
    pub channels: Vec<ChannelDTO>,
}

/// The kinds of notice channels are chosen for, as the settings and the path name them.
pub mod kind {
    pub const MENTIONED: &str = "mentioned";
    pub const SHARED_WITH_YOU: &str = "shared-with-you";
    pub const INVITED_TO_PROJECT: &str = "invited-to-project";
    pub const ROLE_CHANGED: &str = "role-changed";
    pub const FEEDBACK_GIVEN: &str = "feedback-given";
    pub const REPLIED: &str = "replied";
}

pub mod refused {
    pub const CHANNEL_NOT_OFFERED: &str = "channel-not-offered";

    pub const EVERY: [&str; 1] = [CHANNEL_NOT_OFFERED];
}

pub mod role {
    pub const OWNER: &str = "owner";
    pub const AUTHOR: &str = "author";
    pub const READER: &str = "reader";
}
