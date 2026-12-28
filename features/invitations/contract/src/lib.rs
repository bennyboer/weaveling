use serde::{Deserialize, Serialize};

/// Invites several people at once, into the instance or into a project as one role: each address typed,
/// and, into a project, each account picked among those the inviter works with, by its id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InviteRequest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<String>,
    #[serde(default)]
    pub scope: ScopeDTO,
}

/// How many people may be invited at once, addresses typed and accounts picked together.
pub const MOST_INVITED_AT_ONCE: usize = 20;

/// Someone the inviter works with, offered to be picked: the account, its name,
/// and the names of the projects the two share now. Never an address, nor a role.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct WorkedWithDTO {
    pub account: String,
    pub name: String,
    pub projects: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct DeclineInvitationRequest {
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ScopeDTO {
    #[default]
    Instance,
    Project {
        project: String,
        role: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitationSummaryDTO {
    pub id: String,
    #[serde(default)]
    pub version: u64,
    /// The address it went to; none for one made for an account picked by its name, whose address is never told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// The account it was made for, picked by its name, which is told by a notice; none for an address typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The name of the account it was made for; none for an address, or once that account is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub issued_at: String,
    pub until: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined_for: Option<String>,
    #[serde(default)]
    pub scope: ScopeDTO,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitationToYouDTO {
    pub id: String,
    pub project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_by: Option<String>,
    pub until: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitationPageDTO {
    pub invitations: Vec<InvitationSummaryDTO>,
    pub next: Option<String>,
}

pub mod status {
    pub const OPEN: &str = "open";
    pub const EXPIRED: &str = "expired";
    pub const DECLINED: &str = "declined";
}

pub const ISSUED: &str = "invitation.issued";
pub const ACCEPTED: &str = "invitation.accepted";
pub const WITHDRAWN: &str = "invitation.withdrawn";
pub const DECLINED: &str = "invitation.declined";
pub const RETIRED: &str = "invitation.retired";
pub const EVERY_INVITATION: &str = "invitation.#";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum InvitationEventDTO {
    #[serde(rename = "ISSUED")]
    /// `token` is the link's, told so whoever tells the address of it can give the link;
    /// it is kept nowhere but in the message.
    Issued {
        to: String,
        digest: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        until: String,
        #[serde(default)]
        scope: ScopeDTO,
        #[serde(default)]
        by_an_operator: bool,
        /// The account it was made for, where the inviter picked it by its name; its address is then never told.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    #[serde(rename = "ACCEPTED")]
    Accepted {
        #[serde(default)]
        scope: ScopeDTO,
    },
    #[serde(rename = "WITHDRAWN")]
    Withdrawn,
    #[serde(rename = "DECLINED")]
    Declined { reason: String },
    #[serde(rename = "RETIRED")]
    Retired,
}

pub mod role {
    pub const OWNER: &str = "owner";
    pub const AUTHOR: &str = "author";
    pub const READER: &str = "reader";
}

pub mod decline_reason {
    pub const ADDRESS_HAS_ACCOUNT: &str = "address-has-account";
    pub const TURNED_DOWN: &str = "turned-down";
}

pub mod refused {
    pub const NOT_AN_OPERATOR: &str = "not-an-operator";
    pub const EMAIL_MALFORMED: &str = "email-malformed";
    pub const EMAIL_TOO_LONG: &str = "email-too-long";
    pub const THROTTLED: &str = "too-many-tries";
    pub const PUBLIC_URL_MISSING: &str = "public-url-missing";
    pub const INVITATION_ID_INVALID: &str = "invitation-id-invalid";
    pub const INVITATION_NOT_FOUND: &str = "invitation-not-found";
    pub const INVITATION_ALREADY_ACCEPTED: &str = "invitation-already-accepted";
    pub const NOT_AN_OWNER: &str = "not-an-owner";
    pub const ROLE_UNKNOWN: &str = "role-unknown";
    pub const INVITATION_INVALID: &str = "invitation-invalid";
    pub const INVITATION_EXPIRED: &str = "invitation-expired";
    pub const NOBODY_INVITED: &str = "nobody-invited";
    pub const TOO_MANY_INVITED: &str = "too-many-invited";

    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 15] = [
        NOT_AN_OPERATOR,
        EMAIL_MALFORMED,
        EMAIL_TOO_LONG,
        THROTTLED,
        PUBLIC_URL_MISSING,
        INVITATION_ID_INVALID,
        INVITATION_NOT_FOUND,
        INVITATION_ALREADY_ACCEPTED,
        NOT_AN_OWNER,
        ROLE_UNKNOWN,
        INVITATION_INVALID,
        INVITATION_EXPIRED,
        NOBODY_INVITED,
        TOO_MANY_INVITED,
        LIMIT_REACHED,
    ];
}
