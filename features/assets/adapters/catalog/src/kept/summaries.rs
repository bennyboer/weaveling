use assets_core::{AssetType, CatalogError, Format, Owner, ProjectLink, UploadsOf, UploadsSorted};
use eventsourcing::AccountId;

use crate::kept::{ACCOUNT, PROJECT};

/// How an owner is written: its kind and its id.
pub(crate) fn to_owner_columns(owner: &Owner) -> (&'static str, String) {
    match owner {
        Owner::Project(project) => (PROJECT, project.to_string()),
        Owner::Account(account) => (ACCOUNT, account.to_string()),
    }
}

/// Reads an owner back from its stored kind and id.
/// An unknown kind is an error.
pub(crate) fn to_owner(kind: &str, owner: &str) -> Result<Owner, CatalogError> {
    match kind {
        PROJECT => Ok(Owner::Project(ProjectLink::from(owner))),
        ACCOUNT => Ok(Owner::Account(AccountId::from(owner))),
        unknown => Err(super::unreadable(format!(
            "no owner is of the kind {unknown}"
        ))),
    }
}

pub(crate) fn to_format(format: &str) -> Result<Format, CatalogError> {
    match format {
        "jpeg" => Ok(Format::Jpeg),
        "png" => Ok(Format::Png),
        "gif" => Ok(Format::Gif),
        "webp" => Ok(Format::Webp),
        unknown => Err(super::unreadable(format!("no format is {unknown}"))),
    }
}

pub(crate) fn to_format_column(format: Format) -> &'static str {
    match format {
        Format::Jpeg => "jpeg",
        Format::Png => "png",
        Format::Gif => "gif",
        Format::Webp => "webp",
    }
}

/// The value the uploads' query is asked for: the uploader's account or the project.
pub(crate) fn to_whose_column(whose: &UploadsOf) -> String {
    match whose {
        UploadsOf::Account(account) => account.to_string(),
        UploadsOf::Project(project) => project.to_string(),
    }
}

/// Builds the SQL for an account's uploads, using the backend's placeholder style.
///
/// The parameters are bound in this order: the account and the page size,
/// then the cursor's size or time (depending on the order) and its id.
/// The project's name is joined for uploads into projects.
pub(crate) fn uploads_query(
    placeholder: fn(usize) -> String,
    whose: &UploadsOf,
    of_type: Option<AssetType>,
    sorted: UploadsSorted,
    after: bool,
) -> String {
    let whose = match whose {
        UploadsOf::Account(_) => format!("summary.uploader = {}", placeholder(1)),
        UploadsOf::Project(_) => format!(
            "summary.owner_kind = '{PROJECT}' AND summary.owner = {}",
            placeholder(1)
        ),
    };
    let key = match sorted {
        UploadsSorted::Largest => "summary.total_size",
        UploadsSorted::Newest => "summary.uploaded_at",
    };
    let mut asked = format!(
        "SELECT summary.id AS id, summary.owner_kind AS owner_kind, summary.owner AS owner, \
         summary.format AS format, summary.width AS width, summary.height AS height, \
         summary.total_size AS total_size, summary.uploaded_at AS uploaded_at, \
         named.name AS project_name \
         FROM asset_summaries summary \
         LEFT JOIN asset_project_names named \
         ON summary.owner_kind = '{PROJECT}' AND named.project = summary.owner \
         WHERE {whose}"
    );
    if let Some(of_type) = of_type {
        let formats: Vec<String> = Format::EVERY
            .into_iter()
            .filter(|format| format.asset_type() == of_type)
            .map(|format| format!("'{}'", to_format_column(format)))
            .collect();
        asked.push_str(&format!(" AND summary.format IN ({})", formats.join(", ")));
    }
    if after {
        let (mark, id) = (placeholder(3), placeholder(4));
        asked.push_str(&format!(
            " AND ({key} < {mark} OR ({key} = {mark} AND summary.id > {id}))"
        ));
    }
    asked.push_str(&format!(
        " ORDER BY {key} DESC, summary.id LIMIT {}",
        placeholder(2)
    ));

    asked
}
