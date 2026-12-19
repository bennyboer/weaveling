use readings_contract::{ExtentDTO, ListedReadingCopyDTO};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::shared::networking::http::ApiError;

crate::shared::ids::id! {
    /// Names a reading copy.
    ReadingCopyId
}

/// What a reading copy holds of the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Book,
    Sections(u32),
    Scenes(u32),
}

/// A reading copy as the project's members find it listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedReadingCopy {
    pub id: ReadingCopyId,
    pub name: String,
    pub maker: Option<String>,
    pub made_by_you: bool,
    pub made_at: OffsetDateTime,
    pub extent: Extent,
    pub open_until: Option<OffsetDateTime>,
    pub deleted_on: Option<OffsetDateTime>,
    pub open: bool,
    pub may_change: bool,
}

/// A listed reading copy as the server tells it; a moment it cannot read is unexpected.
pub fn to_listed_reading_copy(dto: ListedReadingCopyDTO) -> Result<ListedReadingCopy, ApiError> {
    Ok(ListedReadingCopy {
        id: ReadingCopyId::from(dto.id),
        name: dto.name,
        maker: dto.maker,
        made_by_you: dto.made_by_you,
        made_at: crate::readings::reading_copies::moment(&dto.made_at)?,
        extent: match dto.extent {
            ExtentDTO::Book => Extent::Book,
            ExtentDTO::Sections { count } => Extent::Sections(count),
            ExtentDTO::Scenes { count } => Extent::Scenes(count),
        },
        open_until: dto
            .open_until
            .as_deref()
            .map(crate::readings::reading_copies::moment)
            .transpose()?,
        deleted_on: dto
            .deleted_on
            .as_deref()
            .map(crate::readings::reading_copies::moment)
            .transpose()?,
        open: dto.open,
        may_change: dto.may_change,
    })
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}
