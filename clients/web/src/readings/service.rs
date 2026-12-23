use readings_contract::{
    ContentsDTO, ExtendReadingCopyRequest, ListedReadingCopyDTO, MakeReadingCopyRequest,
    OutlinedSectionDTO, ReadingCopyDTO, RenameReadingCopyRequest, SharedDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::projects::model::ProjectId;
use crate::readings::model::{Book, OutlinedSection};
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const LIVE: &str = "/api/readings/live";
const SUBJECT: &str = "work";
const COPIES: &str = "/api/readings/copies";
const COPY: &str = "copy";

pub async fn live_book(project: &ProjectId) -> Result<Book, ApiError> {
    let told: ContentsDTO = http::got(&format!("{LIVE}?project={project}"), SUBJECT).await?;

    Ok(crate::readings::model::to_book(told))
}

/// The sections of a project's work as it is written now, in reading order, without any text.
pub async fn live_outline(project: &ProjectId) -> Result<Vec<OutlinedSection>, ApiError> {
    let told: Vec<OutlinedSectionDTO> =
        http::got(&format!("{LIVE}/outline?project={project}"), SUBJECT).await?;

    Ok(told
        .into_iter()
        .map(crate::readings::model::to_outlined_section)
        .collect())
}

/// Every reading copy of a project, newest first.
pub async fn copies(project: &ProjectId) -> Result<Vec<ListedReadingCopy>, ApiError> {
    let listed: Vec<ListedReadingCopyDTO> =
        http::got(&format!("{COPIES}?project={project}"), SUBJECT).await?;

    listed
        .into_iter()
        .map(crate::readings::reading_copies::to_listed_reading_copy)
        .collect()
}

/// One reading copy, with the work as it was frozen.
pub async fn reading_copy(copy: &ReadingCopyId) -> Result<(ListedReadingCopy, Book), ApiError> {
    let read: ReadingCopyDTO = http::got(&format!("{COPIES}/{copy}"), COPY).await?;

    Ok((
        crate::readings::reading_copies::to_listed_reading_copy(read.copy)?,
        crate::readings::model::to_book(read.contents),
    ))
}

/// A reading copy to make of the work as it is now: the project, the copy's name,
/// what of the work it shares, until when it is open, and when it is deleted.
pub struct CopyToMake {
    pub project: ProjectId,
    pub name: String,
    pub shared: SharedDTO,
    pub open_until: Option<OffsetDateTime>,
    pub deleted_on: Option<OffsetDateTime>,
}

/// Makes a reading copy of the work as it is now, shared under a name.
pub async fn make_copy(copy: CopyToMake) -> Result<ListedReadingCopy, ApiError> {
    let payload = MakeReadingCopyRequest {
        project: copy.project.to_string(),
        name: copy.name,
        shared: copy.shared,
        open_until: copy.open_until.map(to_rfc3339),
        deleted_on: copy.deleted_on.map(to_rfc3339),
    };
    let response = http::sent_with(Request::post(COPIES), &payload).await?;
    let made: ListedReadingCopyDTO = http::parsed(response, COPY).await?;

    crate::readings::reading_copies::to_listed_reading_copy(made)
}

fn to_rfc3339(moment: OffsetDateTime) -> String {
    moment
        .format(&Rfc3339)
        .expect("a moment chosen in the dialog is always representable as RFC 3339")
}

/// Renames a reading copy.
pub async fn rename_copy(copy: &ReadingCopyId, name: &str) -> Result<ListedReadingCopy, ApiError> {
    let payload = RenameReadingCopyRequest {
        name: name.to_owned(),
    };
    let response =
        http::sent_with(Request::put(&format!("{COPIES}/{copy}/name")), &payload).await?;
    let renamed: ListedReadingCopyDTO = http::parsed(response, COPY).await?;

    crate::readings::reading_copies::to_listed_reading_copy(renamed)
}

/// Deletes a reading copy for good, with its feedback.
pub async fn delete_copy(copy: &ReadingCopyId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{COPIES}/{copy}"))).await?;

    http::checked(response, COPY).await?;

    Ok(())
}

/// Moves a reading copy's times later.
pub async fn extend_copy(
    copy: &ReadingCopyId,
    open_until: Option<OffsetDateTime>,
    deleted_on: Option<OffsetDateTime>,
) -> Result<ListedReadingCopy, ApiError> {
    let payload = ExtendReadingCopyRequest {
        open_until: open_until.map(to_rfc3339),
        deleted_on: deleted_on.map(to_rfc3339),
    };
    let response =
        http::sent_with(Request::put(&format!("{COPIES}/{copy}/times")), &payload).await?;
    let extended: ListedReadingCopyDTO = http::parsed(response, COPY).await?;

    crate::readings::reading_copies::to_listed_reading_copy(extended)
}
