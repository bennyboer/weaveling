use guests_contract::{
    CameBackDTO, ComeBackRequest, ConsentRequest, ForWhomDTO, ForgetMeRequest, GuestInvitationDTO,
    GuestsStatusResponse, InvitedToDTO, InvitedToRequest, IssuedInvitationResponse,
    JoinAsAccountRequest, JoinAsGuestRequest, JoinedDTO, JoinedGuestDTO, JoinedSubjectDTO,
    KnownGuestDTO, MailedResponse, MakeGuestInvitationsRequest, RenameGuestRequest,
    SendOwnLinkAgainRequest, SignedInGuestDTO, SubjectDTO,
};

use crate::guests::model::{
    GuestId, GuestInvitation, GuestInvitationId, InvitedTo, Joined, JoinedGuest, JoinedSubject,
    KnownGuest, KnownGuestId,
};
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;
use crate::speech::language::Language;

const INVITATIONS: &str = "/api/guests/invitations";
const INVITATION: &str = "invitation";

/// The invitations to a copy, the newest first, those withdrawn after all that still work.
pub async fn invitations_to(copy: &ReadingCopyId) -> Result<Vec<GuestInvitation>, ApiError> {
    let on = SubjectDTO::ReadingCopy(copy.to_string());
    let listed: Vec<GuestInvitationDTO> =
        http::got(&format!("{INVITATIONS}?subject={on}"), INVITATION).await?;

    listed
        .into_iter()
        .map(crate::guests::model::to_guest_invitation)
        .collect()
}

pub async fn issue_invitation(
    copy: &ReadingCopyId,
    purpose: &str,
    at_most: Option<u32>,
    password: Option<String>,
) -> Result<GuestInvitation, ApiError> {
    let for_whom = ForWhomDTO::Anyone {
        purpose: purpose.to_owned(),
        at_most,
    };

    issued(copy, password, for_whom)
        .await?
        .into_iter()
        .next()
        .ok_or(ApiError::Unexpected)
}

/// Invitations by email to a reading copy: the addresses, the known guests picked by their id,
/// the password the links ask, if any, and the language the mails are written in.
pub struct EmailInvitations {
    pub reading_copy: ReadingCopyId,
    pub emails: Vec<String>,
    pub known: Vec<KnownGuestId>,
    pub password: Option<String>,
    pub language: Language,
}

/// Invites each address, and each known guest picked by their id, to a copy by a link of its own,
/// mailed to an address where the mail can go out, in the language given; a known guest is told in theirs.
pub async fn invite_by_email(
    invitations: EmailInvitations,
) -> Result<Vec<GuestInvitation>, ApiError> {
    let language = Some(invitations.language.tag().to_owned());

    issued(
        &invitations.reading_copy,
        invitations.password,
        ForWhomDTO::People {
            emails: invitations.emails,
            language,
            known: invitations
                .known
                .iter()
                .map(|known| known.as_str().to_owned())
                .collect(),
        },
    )
    .await
}

/// Invites a known guest to a copy by a link of their own, told in the language they joined with.
pub async fn invite_known_guest(
    copy: &ReadingCopyId,
    known: &KnownGuestId,
) -> Result<Vec<GuestInvitation>, ApiError> {
    issued(
        copy,
        None,
        ForWhomDTO::People {
            emails: Vec::new(),
            language: None,
            known: vec![known.as_str().to_owned()],
        },
    )
    .await
}

async fn issued(
    copy: &ReadingCopyId,
    password: Option<String>,
    for_whom: ForWhomDTO,
) -> Result<Vec<GuestInvitation>, ApiError> {
    let payload = MakeGuestInvitationsRequest {
        subject: SubjectDTO::ReadingCopy(copy.to_string()),
        password,
        for_whom,
    };
    let response = http::sent_with(Request::post(INVITATIONS), &payload).await?;
    let issued: Vec<IssuedInvitationResponse> = http::parsed(response, INVITATION).await?;

    issued
        .into_iter()
        .map(|issued| crate::guests::model::to_guest_invitation(issued.invitation))
        .collect()
}

/// Shares a link made for an address with it again; whoever shared it is told if it cannot be mailed.
pub async fn mail_again(invitation: &GuestInvitationId) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{INVITATIONS}/{invitation}/mail"))).await?;

    http::checked(response, INVITATION).await.map(|_| ())
}

/// Whether this Weaveling instance mails guests, so they may be invited by email.
pub async fn mails_guests() -> Result<bool, ApiError> {
    let told: GuestsStatusResponse = http::got("/api/guests/status", INVITATION).await?;

    Ok(told.mails)
}

/// Withdraws an invitation for good: its link leads nowhere any more, and nobody joins through it.
pub async fn withdraw(invitation: &GuestInvitationId) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!(
        "{INVITATIONS}/{invitation}/withdrawn"
    )))
    .await?;

    http::checked(response, INVITATION).await.map(|_| ())
}

const GUESTS: &str = "/api/guests";
const GUEST: &str = "guest";

/// Who joined a copy, for its project's owners and authors.
pub async fn guests_on(copy: &ReadingCopyId) -> Result<Vec<JoinedGuest>, ApiError> {
    let on = SubjectDTO::ReadingCopy(copy.to_string());
    let listed: Vec<JoinedGuestDTO> = http::got(&format!("{GUESTS}?subject={on}"), GUEST).await?;

    listed
        .into_iter()
        .map(crate::guests::model::to_joined_guest)
        .collect()
}

/// Shuts someone who joined out of the copy.
const KNOWN: &str = "/api/guests/known";
const KNOWN_GUEST: &str = "known-guest";

/// The known guests of a project, before any copy of it is made, to pick among when making one.
pub async fn known_guests_in_project(project: &str) -> Result<Vec<KnownGuest>, ApiError> {
    let listed: Vec<KnownGuestDTO> =
        http::got(&format!("{KNOWN}?project={project}"), KNOWN_GUEST).await?;

    listed
        .into_iter()
        .map(crate::guests::model::to_known_guest)
        .collect()
}

/// The known guests of the project the copy belongs to, for its owners and authors.
pub async fn known_guests_around(copy: &ReadingCopyId) -> Result<Vec<KnownGuest>, ApiError> {
    let on = SubjectDTO::ReadingCopy(copy.to_string());
    let listed: Vec<KnownGuestDTO> =
        http::got(&format!("{KNOWN}?subject={on}"), KNOWN_GUEST).await?;

    listed
        .into_iter()
        .map(crate::guests::model::to_known_guest)
        .collect()
}

/// Forgets a known guest, so they are no longer offered to be invited again.
/// They keep reading where they joined.
pub async fn forget_known_guest(known: &KnownGuestId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{KNOWN}/{known}"))).await?;

    http::checked(response, KNOWN_GUEST).await.map(|_| ())
}

/// Forgets a known guest as if they had asked to be forgotten: their access ends and their drafts go.
pub async fn forget_known_guest_entirely(known: &KnownGuestId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{KNOWN}/{known}/entirely"))).await?;

    http::checked(response, KNOWN_GUEST).await.map(|_| ())
}

pub async fn shut_out(guest: &GuestId) -> Result<(), ApiError> {
    let response = http::sent(Request::put(&format!("{GUESTS}/{guest}/shut-out"))).await?;

    http::checked(response, GUEST).await.map(|_| ())
}

/// Sends someone who left an address a new link of their own by mail; the one before stops working,
/// and their sessions end. Answers whether the mail went out.
pub async fn send_link_again(guest: &GuestId) -> Result<bool, ApiError> {
    let response = http::sent(Request::post(&format!("{GUESTS}/{guest}/link"))).await?;
    let told: MailedResponse = http::parsed(response, GUEST).await?;

    Ok(told.mailed)
}

/// Lets someone shut out back in.
pub async fn let_back_in(guest: &GuestId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{GUESTS}/{guest}/shut-out"))).await?;

    http::checked(response, GUEST).await.map(|_| ())
}

const JOIN: &str = "/api/guests/join";
const LINK: &str = "link";

/// What a link leads to; none where it leads nowhere, withdrawn or never made.
pub async fn invited_to(token: &str) -> Result<Option<InvitedTo>, ApiError> {
    let payload = InvitedToRequest {
        token: token.to_owned(),
    };
    let response = http::sent_with(Request::post("/api/guests/invited-to"), &payload).await?;
    match http::parsed::<InvitedToDTO>(response, LINK).await {
        Ok(told) => crate::guests::model::to_invited_to(told).map(Some),
        Err(ApiError::NotFound(_)) => Ok(None),
        Err(failure) => Err(failure),
    }
}

/// Joining through a link as a guest: the link's token, the name to join under, perhaps an address
/// for their own link, the password the link asks, and the purposes consented to with the address.
pub struct JoiningAsGuest {
    pub token: String,
    pub name: String,
    pub email: Option<String>,
    pub password: Option<String>,
    pub consents: Vec<String>,
}

/// Joins through a link as a guest, under a name, perhaps leaving an address for their own link,
/// and with it consenting to the purposes given.
pub async fn join_as_guest(joining: JoiningAsGuest) -> Result<Joined, ApiError> {
    let JoiningAsGuest {
        token,
        name,
        email,
        password,
        consents,
    } = joining;
    let payload = JoinAsGuestRequest {
        token,
        name,
        consents: if email.is_some() {
            consents
        } else {
            Vec::new()
        },
        language: email
            .as_ref()
            .map(|_| crate::speech::spoken_here().tag().to_owned()),
        email,
        password,
    };
    let response = http::sent_with(Request::post(JOIN), &payload).await?;
    let joined: JoinedDTO = http::parsed(response, LINK).await?;

    Ok(crate::guests::model::to_joined(joined))
}

/// Joins through a link as the account signed in.
pub async fn join_as_account(token: &str, password: Option<String>) -> Result<Joined, ApiError> {
    let payload = JoinAsAccountRequest {
        token: token.to_owned(),
        password,
    };
    let response = http::sent_with(Request::post(&format!("{JOIN}/as-account")), &payload).await?;
    let joined: JoinedDTO = http::parsed(response, LINK).await?;

    Ok(crate::guests::model::to_joined(joined))
}

/// What the account signed in joined through links, the newest first.
pub async fn joined() -> Result<Vec<JoinedSubject>, ApiError> {
    let joined: Vec<JoinedSubjectDTO> = http::got("/api/guests/joined", LINK).await?;

    joined
        .into_iter()
        .map(crate::guests::model::to_joined_subject)
        .collect()
}

/// Comes back through a guest's own link, as that guest: who they are, and what they read.
pub async fn come_back(token: &str) -> Result<CameBackDTO, ApiError> {
    let payload = ComeBackRequest {
        token: token.to_owned(),
    };
    let response = http::sent_with(Request::post("/api/guests/sessions"), &payload).await?;

    http::parsed(response, LINK).await
}

/// Signs a guest in once through a link a mail carried, as that guest: who they are, and what they read.
pub async fn sign_in_once(token: &str) -> Result<CameBackDTO, ApiError> {
    let payload = ComeBackRequest {
        token: token.to_owned(),
    };
    let response = http::sent_with(Request::post("/api/guests/sessions/once"), &payload).await?;

    http::parsed(response, LINK).await
}

/// The guest signed in on this device, and what they read; refused where no guest's session is held.
pub async fn signed_in_guest() -> Result<SignedInGuestDTO, ApiError> {
    http::got("/api/guests/sessions/current", SESSION).await
}

const SESSION: &str = "session";

/// The guest signed in goes by another name from now on.
pub async fn rename(name: &str) -> Result<(), ApiError> {
    let payload = RenameGuestRequest {
        name: name.to_owned(),
    };
    let response = http::sent_with(Request::put("/api/guests/current/name"), &payload).await?;

    http::checked(response, SESSION).await.map(|_| ())
}

/// Whether the guest signed in consents to a purpose, from now on.
pub async fn give_consent(purpose: &str, given: bool) -> Result<(), ApiError> {
    let payload = ConsentRequest { given };
    let response = http::sent_with(
        Request::put(&format!("/api/guests/current/consents/{purpose}")),
        &payload,
    )
    .await?;

    http::checked(response, SESSION).await.map(|_| ())
}

/// Has the guest signed in sent their own link again, to the address they joined with.
pub async fn send_own_link() -> Result<(), ApiError> {
    let response = http::sent(Request::post("/api/guests/current/link")).await?;

    http::checked(response, SESSION).await.map(|_| ())
}

/// Forgets the guest signed in in the project, ending their sessions on every device,
/// and where asked takes the words from what they submitted.
pub async fn forget_me(delete_comments: bool) -> Result<(), ApiError> {
    let response = http::sent(
        Request::delete("/api/guests/current").query([("delete_comments", flag(delete_comments))]),
    )
    .await?;

    http::checked(response, SESSION).await.map(|_| ())
}

/// Forgets whoever a guest invitation mail was meant for, by the token of its link,
/// and where asked keeps the project from inviting their address again
/// and takes the words from what they submitted.
pub async fn forget_by_link(
    token: &str,
    block: bool,
    delete_comments: bool,
) -> Result<(), ApiError> {
    let asked = ForgetMeRequest {
        token: token.to_string(),
        block,
        delete_comments,
    };
    let response = http::sent_with(Request::post("/api/guests/forget"), &asked).await?;

    http::checked(response, LINK).await.map(|_| ())
}

/// A yes or no as a query gives it.
fn flag(set: bool) -> &'static str {
    if set { "true" } else { "false" }
}

/// Ends the guest's session on this device, their others left as they are.
pub async fn leave() -> Result<(), ApiError> {
    let response = http::sent(Request::delete("/api/guests/sessions/current")).await?;

    http::checked(response, SESSION).await.map(|_| ())
}

/// Asks for a guest's own link to be sent again, to the address they joined with through this link.
/// The answer is the same whether the address is known or not.
pub async fn send_own_link_again(token: &str, email: &str) -> Result<(), ApiError> {
    let payload = SendOwnLinkAgainRequest {
        token: token.to_owned(),
        email: email.to_owned(),
    };
    let response = http::sent_with(Request::post("/api/guests/links/resend"), &payload).await?;

    http::checked(response, LINK).await.map(|_| ())
}
