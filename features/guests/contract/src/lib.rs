use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

mod hearing;

/// An invitation issued, a guest joined through it, and one withdrawn or deleted, published for whoever needs to hear of it.
pub const ISSUED: &str = "guest-invitation.issued";
pub const GUEST_JOINED: &str = "guest-invitation.guest-joined";
pub const WITHDRAWN: &str = "guest-invitation.withdrawn";
pub const DELETED: &str = "guest-invitation.deleted";
pub const SHARED_AGAIN: &str = "guest-invitation.shared-again";
pub const INVITING_AGAIN_PREVENTED: &str = "guest-invitation.inviting-again-prevented";
pub const EVERY_GUEST_INVITATION: &str = "guest-invitation.#";

/// The cookie a guest's session is held in. The `__Host-` prefix makes browsers take it
/// only from this host, over https, for every path, so no sibling subdomain can set one in its place.
pub const GUEST_SESSION_COOKIE: &str = "__Host-weaveling_guest";

/// A guest joined, a guest's access token renewed, and a guest renamed, published for whoever needs to hear of it.
pub const JOINED: &str = "guest.joined";
pub const ACCESS_TOKEN_RENEWED: &str = "guest.access-token-renewed";
pub const RENAMED: &str = "guest.renamed";
pub const SHUT_OUT: &str = "guest.shut-out";
pub const LET_BACK_IN: &str = "guest.let-back-in";
pub const SHUT_OUT_SETTLED: &str = "guest.shut-out-settled";
pub const FORGOTTEN: &str = "guest.forgotten";

/// What happened to a guest, as it is published: through which invitation they joined, to what, and who joined.
/// A guest's address and access token stay with the guest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum GuestEventDTO {
    #[serde(rename = "JOINED")]
    Joined {
        invitation: String,
        subject: SubjectDTO,
        #[serde(flatten)]
        who: JoinerDTO,
    },
    /// The guest's own link was sent again; the new token stays with the guest.
    #[serde(rename = "ACCESS_TOKEN_RENEWED")]
    AccessTokenRenewed,
    /// The guest goes by another name from now on.
    #[serde(rename = "RENAMED")]
    Renamed {
        #[serde(rename = "guest_name")]
        name: String,
    },
    /// The guest may no longer read what they joined, nor comment on it; whom it is about, the context tells.
    #[serde(rename = "SHUT_OUT")]
    ShutOut,
    /// The guest shut out may read and comment again.
    #[serde(rename = "LET_BACK_IN")]
    LetBackIn,
    /// The guest's shut-out settled: they stayed shut out for seven days without being let back in, so it is no longer
    /// taken for a mistake that may be undone as if it never happened. Whatever was kept for them in case it was undone
    /// may be let go now. They may still be let back in later, and a shut-out after that settles of its own.
    /// Whom it is about, the context tells.
    #[serde(rename = "SHUT_OUT_SETTLED")]
    ShutOutSettled,
    /// The guest is forgotten whole, with the invitation they joined through: whatever is kept of them is to be let go,
    /// and nothing told of them later is to bring them back. Whom it is about, the context tells.
    /// Where they asked for their comments to be deleted, it says so; a guest with an account keeps them,
    /// as what an account wrote is deleted only with the account.
    #[serde(rename = "FORGOTTEN")]
    Forgotten {
        #[serde(default)]
        delete_comments: bool,
    },
}

/// Whom a project knows as its guest joined, consented, left and forgotten, published for whoever needs to hear of it.
pub mod known_project_guest {
    pub const JOINED: &str = "known-project-guest.joined";
    pub const CONSENT_GIVEN: &str = "known-project-guest.consent-given";
    pub const CONSENT_WITHDRAWN: &str = "known-project-guest.consent-withdrawn";
    pub const CONTACTED: &str = "known-project-guest.contacted";
    pub const RENAMED: &str = "known-project-guest.renamed";
    pub const LEFT: &str = "known-project-guest.left";
    pub const FORGOTTEN: &str = "known-project-guest.forgotten";
    pub const EVERY: &str = "known-project-guest.#";
}

/// What happened to someone a project knows as its guest, as it is published: the guests they joined as,
/// and the purposes they consent to, as [`purpose`] names them. The project, and the account they are known as
/// where they are, the context tells; the address they are known by stays with them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum KnownProjectGuestEventDTO {
    #[serde(rename = "JOINED")]
    Joined { guest: String },
    #[serde(rename = "CONSENT_GIVEN")]
    ConsentGiven { purpose: String },
    #[serde(rename = "CONSENT_WITHDRAWN")]
    ConsentWithdrawn { purpose: String },
    /// The owners or authors invited their address again.
    #[serde(rename = "CONTACTED")]
    Contacted,
    /// A guest they joined as goes by another name; the name stays with them.
    #[serde(rename = "RENAMED")]
    Renamed,
    #[serde(rename = "LEFT")]
    Left { guest: String },
    /// They are forgotten whole, with the last guest they joined as: whatever is kept of them is to be let go.
    #[serde(rename = "FORGOTTEN")]
    Forgotten,
}

/// A guest a piece of feedback mentions, told so they may be mailed, as a follow-up of the mention heard.
pub const MENTION_TOLD: &str = "guest-mention.told";

/// A guest a piece of feedback mentions who left an address and consents to be told of mentions by mail:
/// where to mail them, the one-time token that signs them in once, the piece and the copy it lies in, with its name,
/// and the account that mentioned them, none where the instance runs without accounts.
/// It carries the address and the token, so only whoever mails it takes it in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestMentionToldDTO {
    pub guest: String,
    pub email: String,
    pub token: String,
    pub feedback: String,
    pub project: String,
    pub subject: SubjectDTO,
    pub subject_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mentioned_by: Option<String>,
    /// The language the guest joined in, as its tag, which the mail goes out in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// What the mention quotes, each guest it mentions named as they joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<MentionQuoteDTO>,
}

/// What a guest's mention quotes: the passage its thread is on, if any, and what the comment said.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MentionQuoteDTO {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<String>,
    pub said: Vec<MentionQuotedDTO>,
}

/// A stretch of a comment quoted: its text, an account it mentions by its id,
/// or a guest it mentions by the name they joined with, none where the guest is gone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MentionQuotedDTO {
    Text(String),
    Account(String),
    Guest(Option<String>),
}

/// Who joined, as it is published: an account outside the project, by its id,
/// or someone without an account, by the name they go by.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum JoinerDTO {
    Account {
        account: String,
    },
    Named {
        #[serde(rename = "guest_name")]
        name: String,
    },
}

/// What happened to an invitation, as it is published. Its password never goes out.
/// The token its link ends with goes out only for a link made for an address.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum GuestInvitationEventDTO {
    #[serde(rename = "ISSUED")]
    Issued {
        subject: SubjectDTO,
        #[serde(flatten)]
        meant: PublishedMeantDTO,
        asks_password: bool,
        /// The token its link ends with, for a link made for an address alone,
        /// so the account at that address can be led to it. The token of a link passed on by hand never goes out.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// The token that forgets whoever it was meant for, for a link made for an address alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forget_token: Option<String>,
        /// What it shared, as it was named when it was issued.
        subject_name: String,
        /// Until when what it shared was open for feedback when it was issued, in RFC 3339; none for no end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_until: Option<String>,
        /// The language its mails go out in, as its tag, for a link made for an address alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    /// A guest joined through it; who they are stays with the guest.
    #[serde(rename = "GUEST_JOINED")]
    GuestJoined { guest: String },
    #[serde(rename = "WITHDRAWN")]
    Withdrawn,
    /// Deleted with what it invited to.
    #[serde(rename = "DELETED")]
    Deleted,
    /// Shared again with the address it was made for, telling what it shares as it was then.
    #[serde(rename = "SHARED_AGAIN")]
    SharedAgain {
        subject: SubjectDTO,
        #[serde(flatten)]
        meant: PublishedMeantDTO,
        asks_password: bool,
        /// The token its link ends with, so the account at that address can be led to it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// The token that forgets whoever it was meant for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        forget_token: Option<String>,
        subject_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_until: Option<String>,
        /// The language its mails go out in, as its tag, for a link made for an address alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
    },
    /// The address it was meant for prevents its project from inviting it again.
    /// The address never goes out, only its keyed digest, as the instance's address key draws it.
    #[serde(rename = "INVITING_AGAIN_PREVENTED")]
    InvitingAgainPrevented {
        project: String,
        address_digest: String,
    },
}

/// What an invitation lets guests read and comment on: for now a reading copy.
/// Written as its kind and its id, `reading_copy:{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum SubjectDTO {
    ReadingCopy(String),
}

/// A subject whose kind is not known, or that names nothing; it holds what was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownSubject(pub String);

/// An invitation for guests to a subject, as owners and authors of its project find it listed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestInvitationDTO {
    pub id: String,
    #[serde(flatten)]
    pub meant: MeantDTO,
    /// The token its link ends with, kept so the link can be copied again; none once it is withdrawn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// How many joined through it.
    pub joined: u32,
    pub asks_password: bool,
    /// When it was made, in RFC 3339.
    pub issued_at: String,
    /// When it was withdrawn, in RFC 3339; none while it works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn_at: Option<String>,
}

/// Whom an invitation is meant for, as its owners and authors find it listed, written as `"for"` beside
/// what that needs: anyone its link is passed on to by hand, with what it is for and perhaps how many may join;
/// the one person at an address it was made for and mailed to, marked where they are a known guest;
/// a known guest at an address they gave themselves, never told, so by the name they joined with;
/// or an account, told by a notice, by its name. A name is none once its account is deleted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "for", rename_all = "snake_case")]
pub enum MeantDTO {
    Anyone {
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
    },
    Address {
        email: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        known: bool,
    },
    KnownGuest {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Account {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
}

impl MeantDTO {
    /// What tells it apart among the others: what it is for, the address it was made for, or the name of whom
    /// it was made for; nothing once that account is deleted.
    pub fn named(&self) -> &str {
        match self {
            Self::Anyone { purpose, .. } => purpose,
            Self::Address { email, .. } => email,
            Self::KnownGuest { name } | Self::Account { name } => {
                name.as_deref().unwrap_or_default()
            }
        }
    }
}

/// How many people may be invited at once, addresses typed and known guests picked together.
pub const MOST_PEOPLE_AT_ONCE: usize = 20;

/// Whom an invitation issued is meant for, as it is published, written as `"for"` beside what that needs:
/// anyone its link is passed on to, with what it is for and perhaps how many may join;
/// or one address, so the account at that address can be told of it.
/// A listener may use the address to find that account, but never keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "for", rename_all = "snake_case")]
pub enum PublishedMeantDTO {
    Anyone {
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
    },
    Address {
        email: String,
    },
    Account {
        account: String,
    },
}

/// What the guests feature of this Weaveling instance can do, as owners and authors sharing a subject need to know.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct GuestsStatusResponse {
    /// Whether guests are mailed here, so they may be invited by email.
    pub mails: bool,
}

/// New invitations for guests to a subject: one link to pass on by hand, or a link for each address, mailed to it.
/// Either way, each link asks the same password, if one is given.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MakeGuestInvitationsRequest {
    pub subject: SubjectDTO,
    /// The password whoever follows a link is asked for; none where it asks none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(flatten)]
    pub for_whom: ForWhomDTO,
}

/// Whom new invitations are for, written as `"for"` beside what that needs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "for", rename_all = "snake_case")]
pub enum ForWhomDTO {
    /// One link for whoever it is passed on to: what it is for, and how many may join through it, if not anyone.
    Anyone {
        purpose: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u32>,
    },
    /// A link of their own for each person, that only they join through: one for each address typed,
    /// mailed to it in the language given, as its tag; and one for each known guest picked, by their id,
    /// told in the language they joined with, or by a notice to their account.
    People {
        emails: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        known: Vec<String>,
    },
}

/// Whether the mail with a guest's own link went out again.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MailedResponse {
    pub mailed: bool,
}

/// An invitation just made.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct IssuedInvitationResponse {
    pub invitation: GuestInvitationDTO,
}

/// Someone who joined a subject, as its owners and authors find them listed: their name, whether they joined with
/// an account or left an address to be reached by, the link they came through, when they joined,
/// and since when they are shut out, if they are. Their address itself is never told.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct JoinedGuestDTO {
    pub guest: String,
    /// The name they go by, or an account's; none once that account is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub with_account: bool,
    pub left_email: bool,
    pub through: ThroughDTO,
    pub joined_at: String,
    /// When they were shut out, in RFC 3339; none while they are let in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shut_out_at: Option<String>,
}

/// Someone the owners and authors of a project may invite again, as they find them in the share dialog:
/// the name they joined with, the copies they joined, and when they were last contacted.
/// The address is told only where owners or authors invited it themselves, never one a guest typed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct KnownGuestDTO {
    pub id: String,
    /// The name they joined with, or an account's; none once that account is deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub with_account: bool,
    /// The names of the copies they joined.
    pub copies: Vec<String>,
    pub last_contacted_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invited_address: Option<String>,
    /// Where they stand in the subject the list was asked around: invited to it, or joined it; none if neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_subject: Option<InSubjectDTO>,
}

/// Where a known guest stands in a subject: invited to it and not joined yet, or joined it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InSubjectDTO {
    Invited,
    Joined,
}

/// What told apart the link someone came through, written as `{"purpose": …}` or `{"address": …}`:
/// what it was for, where it was passed on by hand, or the address it was made for.
/// The address is the one the owners and authors invited, never one a guest typed themselves.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThroughDTO {
    Purpose(String),
    Address(String),
    /// Made for the account that joined, told by a notice; written as `"account"`.
    Account,
}

impl ThroughDTO {
    /// The purpose, or the address, as it is shown; nothing for an account, named as whoever joined.
    pub fn named(&self) -> &str {
        match self {
            Self::Purpose(purpose) => purpose,
            Self::Address(email) => email,
            Self::Account => "",
        }
    }
}

/// Whose known guests are listed: those around a subject, each standing in it or not, as `?subject=` names it;
/// or those of a project, before any copy of it is made, as `?project=` names it. One or the other, never both.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum KnownGuestsQuery {
    Around(KnownAround),
    OfProject(KnownOfProject),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KnownAround {
    pub subject: SubjectDTO,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct KnownOfProject {
    pub project: String,
}

/// The subject whose invitations are listed, as `?subject=` names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitationsOnQuery {
    pub subject: SubjectDTO,
}

impl SubjectDTO {
    /// The kind of subject, as it is written before its id.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ReadingCopy(_) => "reading_copy",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::ReadingCopy(id) => id,
        }
    }
}

impl fmt::Display for SubjectDTO {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReadingCopy(id) => write!(f, "{}:{id}", self.kind()),
        }
    }
}

impl FromStr for SubjectDTO {
    type Err = UnknownSubject;

    fn from_str(written: &str) -> Result<Self, UnknownSubject> {
        match written.split_once(':').filter(|(_, id)| !id.is_empty()) {
            Some(("reading_copy", id)) => Ok(Self::ReadingCopy(id.to_owned())),
            _ => Err(UnknownSubject(written.to_owned())),
        }
    }
}

impl TryFrom<String> for SubjectDTO {
    type Error = UnknownSubject;

    fn try_from(written: String) -> Result<Self, UnknownSubject> {
        written.parse()
    }
}

impl From<SubjectDTO> for String {
    fn from(subject: SubjectDTO) -> Self {
        subject.to_string()
    }
}

impl fmt::Display for UnknownSubject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} names no subject", self.0)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_invitation_issued_is_published_saying_whom_it_is_meant_for() {
        // given: one invitation issued for a writing group of eight, and one for an address
        let issued = |meant, token| GuestInvitationEventDTO::Issued {
            subject: SubjectDTO::ReadingCopy("copy_1".to_owned()),
            meant,
            asks_password: false,
            token,
            forget_token: None,
            subject_name: "Draft".to_owned(),
            open_until: Some("2026-12-17T23:00:00Z".to_owned()),
            language: None,
        };
        let for_group = issued(
            PublishedMeantDTO::Anyone {
                purpose: "Writing group".to_owned(),
                at_most: Some(8),
            },
            None,
        );
        let for_address = issued(
            PublishedMeantDTO::Address {
                email: "lena@example.org".to_owned(),
            },
            Some("token_for_lena".to_owned()),
        );

        // when: each is written to the wire
        let written = (
            serde_json::to_value(&for_group).expect("an event should be written"),
            serde_json::to_value(&for_address).expect("an event should be written"),
        );

        // then: whom it is meant for is told by "for", an address with its link's token
        assert_eq!(
            written,
            (
                json!({
                    "name": "ISSUED",
                    "subject": "reading_copy:copy_1",
                    "for": "anyone",
                    "purpose": "Writing group",
                    "at_most": 8,
                    "asks_password": false,
                    "subject_name": "Draft",
                    "open_until": "2026-12-17T23:00:00Z",
                }),
                json!({
                    "name": "ISSUED",
                    "subject": "reading_copy:copy_1",
                    "for": "address",
                    "email": "lena@example.org",
                    "token": "token_for_lena",
                    "asks_password": false,
                    "subject_name": "Draft",
                    "open_until": "2026-12-17T23:00:00Z",
                }),
            )
        );
        // and: each reads back as it was
        assert_eq!(
            serde_json::from_value::<GuestInvitationEventDTO>(written.0).ok(),
            Some(for_group)
        );
        assert_eq!(
            serde_json::from_value::<GuestInvitationEventDTO>(written.1).ok(),
            Some(for_address)
        );
    }

    #[test]
    fn new_invitations_say_whom_they_are_for_beside_the_subject_and_password() {
        // given: one link for a writing group of eight, and links for two addresses asking a password, mailed in German
        let for_anyone = MakeGuestInvitationsRequest {
            subject: SubjectDTO::ReadingCopy("copy_1".to_owned()),
            password: None,
            for_whom: ForWhomDTO::Anyone {
                purpose: "Writing group".to_owned(),
                at_most: Some(8),
            },
        };
        let for_addresses = MakeGuestInvitationsRequest {
            subject: SubjectDTO::ReadingCopy("copy_1".to_owned()),
            password: Some("weft".to_owned()),
            for_whom: ForWhomDTO::People {
                emails: vec![
                    "lena@example.org".to_owned(),
                    "tomas@example.net".to_owned(),
                ],
                language: Some("de".to_owned()),
                known: vec!["known_priya".to_owned()],
            },
        };

        // when: each is written to the wire
        let written = (
            serde_json::to_value(&for_anyone).expect("a request should be written"),
            serde_json::to_value(&for_addresses).expect("a request should be written"),
        );

        // then: whom they are for is told by "for", beside what that needs
        assert_eq!(
            written,
            (
                json!({
                    "subject": "reading_copy:copy_1",
                    "for": "anyone",
                    "purpose": "Writing group",
                    "at_most": 8,
                }),
                json!({
                    "subject": "reading_copy:copy_1",
                    "password": "weft",
                    "for": "people",
                    "emails": ["lena@example.org", "tomas@example.net"],
                    "language": "de",
                    "known": ["known_priya"],
                }),
            )
        );
        // and: each reads back as it was
        assert_eq!(
            serde_json::from_value::<MakeGuestInvitationsRequest>(written.0).ok(),
            Some(for_anyone)
        );
        assert_eq!(
            serde_json::from_value::<MakeGuestInvitationsRequest>(written.1).ok(),
            Some(for_addresses)
        );
    }

    #[test]
    fn a_subject_reads_back_as_it_was_written_and_nothing_else_is_one() {
        // expect: a reading copy reads back as written
        let copy = SubjectDTO::ReadingCopy("copy_1".to_owned());
        assert_eq!(copy.to_string().parse(), Ok(copy));
        // and: an unknown kind, or none at all, is no subject
        for written in ["feedback:feedback_1", "reading_copy:", "copy_1"] {
            assert_eq!(
                written.parse::<SubjectDTO>(),
                Err(UnknownSubject(written.to_owned()))
            );
        }
    }
}

/// What a link leads to, as whoever follows it is told before joining. Who shared it and what is shared are told
/// only where the link lets someone in: whoever is not let in learns neither, as a link may have been passed on.
/// A link that leads nowhere, withdrawn or never made, answers 404.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InvitedToDTO {
    /// The account following it is a member of the project, and reads the subject there; nothing to join.
    AlreadyMember {
        project: String,
        subject: SubjectDTO,
    },
    Open {
        /// The name of whoever issued the invitation; none once their account is gone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shared_by: Option<String>,
        /// The name of what is shared, as the reading copy is named.
        subject_name: String,
        /// Until when it is open for feedback, in RFC 3339; none for no end.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        open_until: Option<String>,
        asks_password: bool,
        /// The address the link was made for, so the joining page need not ask it again;
        /// told only to whoever holds that link, and none for a link passed on by hand.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
        /// Whether it was made for an account, which alone may join through it, as itself, never as a guest.
        #[serde(default)]
        for_account: bool,
    },
    /// Everyone the link was made for has joined.
    Full,
    /// What it leads to is closed.
    Closed,
}

/// Joining through a link as a guest, without an account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct JoinAsGuestRequest {
    pub token: String,
    /// The name the guest goes by.
    pub name: String,
    /// Where the guest's own link is sent, if they like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// The purposes the guest consents to, as [`purpose`] names them; kept only with an address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub consents: Vec<String>,
    /// The language the guest's mails go out in, as its tag; kept only with an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Joining through a link as the account signed in, which is no member of the project.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct JoinAsAccountRequest {
    pub token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// What joining led to: the subject now open to whoever joined and, for a guest,
/// the token of their own link, told this once, and whether it was mailed to them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct JoinedDTO {
    pub subject: SubjectDTO,
    pub subject_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal_link: Option<String>,
    #[serde(default)]
    pub mailed: bool,
}

/// What an account joined through a link, as it finds it listed among what is shared with it:
/// the subject, its name and the name of the work it is of, who shared it and until when it is open for feedback.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct JoinedSubjectDTO {
    pub subject: SubjectDTO,
    pub subject_name: String,
    /// The name of the work it is of, where it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_name: Option<String>,
    /// The name of whoever issued the invitation it was joined by; none once their account is gone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_by: Option<String>,
    /// Until when it is open for feedback, in RFC 3339; none for no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_until: Option<String>,
    /// When the account joined it, in RFC 3339.
    pub joined_at: String,
}

/// A link followed, to learn what it leads to before joining.
/// The token travels in the body, so it reaches no log of the paths asked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct InvitedToRequest {
    pub token: String,
}

/// A guest's own link, followed to come back as themselves, perhaps on another device.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ComeBackRequest {
    pub token: String,
}

/// Who came back, and to what.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct CameBackDTO {
    /// The name the guest gave.
    pub name: String,
    pub subject: SubjectDTO,
    pub subject_name: String,
}

/// The guest signed in through the session: the name they go by, what they read,
/// and whether they left an address, so their own link can be sent to them again.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SignedInGuestDTO {
    pub name: String,
    pub subject: SubjectDTO,
    pub subject_name: String,
    pub left_email: bool,
    /// The purposes the guest consents to, as [`purpose`] names them; a client leaves out one it does not know.
    #[serde(default)]
    pub consents: Vec<String>,
}

/// Whether the guest signed in consents to a purpose, from now on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ConsentRequest {
    pub given: bool,
}

/// The token from the link in a guest invitation mail that forgets whoever it was meant for,
/// as the body of `POST /api/guests/forget`, so that no log of the address keeps it.
/// With `block`, the project is also kept from inviting their address again.
/// With `delete_comments`, what they submitted keeps its place but loses its words.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ForgetMeRequest {
    pub token: String,
    #[serde(default)]
    pub block: bool,
    #[serde(default)]
    pub delete_comments: bool,
}

/// How the guest signed in asks to be forgotten, as the query of `DELETE /api/guests/current`.
/// With `?delete_comments=true`, what they submitted keeps its place but loses its words.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct ForgetCurrentRequest {
    #[serde(default)]
    pub delete_comments: bool,
}

pub mod purpose {
    pub const MENTIONS_BY_MAIL: &str = "mentions-by-mail";
    pub const INVITE_AGAIN: &str = "invite-again";

    pub const EVERY: [&str; 2] = [MENTIONS_BY_MAIL, INVITE_AGAIN];
}

/// The name a guest signed in asks to go by from now on.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RenameGuestRequest {
    pub name: String,
}

/// A guest's own link asked for again, to the address they joined with, through the link they joined by.
/// The answer is the same whether the address is known or not.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct SendOwnLinkAgainRequest {
    pub token: String,
    pub email: String,
}

/// What a guest's events tell of the guest beside the project, in their context, whatever happened:
/// the subject they joined, written as `kind:id`, and the account they joined as, where they did.
pub mod context {
    pub use ::context::{ACCOUNT, KNOWN_SINCE, SUBJECT};
}

/// The kinds of problem the guests feature answers with, each worded by the client.
pub mod refused {
    pub const PURPOSE_BLANK: &str = "guests-purpose-blank";
    pub const PURPOSE_TOO_LONG: &str = "guests-purpose-too-long";
    pub const PURPOSE_CONTROL_CHARACTER: &str = "guests-purpose-control-character";
    pub const PASSWORD_BLANK: &str = "guests-password-blank";
    pub const PASSWORD_TOO_LONG: &str = "guests-password-too-long";
    pub const NOBODY_MAY_JOIN: &str = "guests-nobody-may-join";
    pub const SUBJECT_CLOSED: &str = "guests-subject-closed";
    pub const INVITATIONS_FOR_AUTHORS: &str = "guests-invitations-for-authors";
    pub const NAME_BLANK: &str = "guests-name-blank";
    pub const NAME_TOO_LONG: &str = "guests-name-too-long";
    pub const NAME_CONTROL_CHARACTER: &str = "guests-name-control-character";
    pub const EMAIL_INVALID: &str = "guests-email-invalid";
    pub const PASSWORD_WRONG: &str = "guests-password-wrong";
    pub const TRIES_HELD_BACK: &str = "guests-tries-held-back";
    pub const INVITATION_FULL: &str = "guests-invitation-full";
    pub const ALREADY_MEMBER: &str = "guests-already-member";
    pub const SHUT_OUT: &str = "guests-shut-out";
    pub const NO_SESSION: &str = "guests-no-session";
    pub const TOO_MANY_PEOPLE: &str = "guests-too-many-people";
    pub const NOT_FOR_AN_ADDRESS: &str = "guests-not-for-an-address";

    /// Every kind, so the client is sure to word each one.
    pub const LIMIT_REACHED: &str = limits::LIMIT_REACHED;

    pub const EVERY: [&str; 21] = [
        PURPOSE_BLANK,
        PURPOSE_TOO_LONG,
        PURPOSE_CONTROL_CHARACTER,
        PASSWORD_BLANK,
        PASSWORD_TOO_LONG,
        NOBODY_MAY_JOIN,
        SUBJECT_CLOSED,
        INVITATIONS_FOR_AUTHORS,
        NAME_BLANK,
        NAME_TOO_LONG,
        NAME_CONTROL_CHARACTER,
        EMAIL_INVALID,
        PASSWORD_WRONG,
        TRIES_HELD_BACK,
        INVITATION_FULL,
        ALREADY_MEMBER,
        SHUT_OUT,
        NO_SESSION,
        TOO_MANY_PEOPLE,
        NOT_FOR_AN_ADDRESS,
        LIMIT_REACHED,
    ];
}
