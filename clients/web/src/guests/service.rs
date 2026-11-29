use gloo_net::http::Request;
use guests_contract::{LinkDTO, MakeLinkRequest, SubjectDTO};

use crate::guests::model::Link;
use crate::http;
use crate::http::ApiError;
use crate::readings::reading_copies::ReadingCopyId;

const LINKS: &str = "/api/guests/links";
const LINK: &str = "link";

/// A copy's links, the newest first, those withdrawn after all that still work.
pub async fn links_of(copy: &ReadingCopyId) -> Result<Vec<Link>, ApiError> {
    let on = SubjectDTO::ReadingCopy(copy.to_string());
    let response = http::sent(Request::get(&format!("{LINKS}?subject={on}"))).await?;
    let listed: Vec<LinkDTO> = http::parsed(response, LINK).await?;

    listed.into_iter().map(Link::try_from).collect()
}

pub async fn make_link(
    copy: &ReadingCopyId,
    purpose: &str,
    at_most: Option<u32>,
    password: Option<String>,
) -> Result<Link, ApiError> {
    let payload = MakeLinkRequest {
        subject: SubjectDTO::ReadingCopy(copy.to_string()),
        purpose: purpose.to_owned(),
        at_most,
        password,
    };
    let response = http::sent_with(Request::post(LINKS), &payload).await?;
    let made: LinkDTO = http::parsed(response, LINK).await?;

    Link::try_from(made)
}

/// Withdraws a link for good: it leads nowhere any more, and nobody joins through it.
pub async fn withdraw(link: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{LINKS}/{link}/withdrawn"))).await?;

    http::checked(response, LINK).await.map(|_| ())
}
