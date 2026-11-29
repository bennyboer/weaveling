use guests_contract::LinkDTO;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::http::ApiError;

/// A link to a reading copy, as owners and authors find it listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    pub purpose: String,
    /// What the link's address ends with; none once it is withdrawn, as it leads nowhere any more.
    pub token: Option<String>,
    pub joined: u32,
    pub at_most: Option<u32>,
    pub asks_password: bool,
    pub made_at: OffsetDateTime,
    pub withdrawn_at: Option<OffsetDateTime>,
}

impl Link {
    pub fn works(&self) -> bool {
        self.withdrawn_at.is_none()
    }

    /// Whether as many joined as it was made for.
    pub fn is_full(&self) -> bool {
        self.at_most.is_some_and(|at_most| self.joined >= at_most)
    }
}

impl TryFrom<LinkDTO> for Link {
    type Error = ApiError;

    fn try_from(dto: LinkDTO) -> Result<Self, ApiError> {
        Ok(Self {
            id: dto.id,
            purpose: dto.purpose,
            token: dto.token,
            joined: dto.joined,
            at_most: dto.at_most,
            asks_password: dto.asks_password,
            made_at: moment(&dto.made_at)?,
            withdrawn_at: dto.withdrawn_at.as_deref().map(moment).transpose()?,
        })
    }
}

fn moment(written: &str) -> Result<OffsetDateTime, ApiError> {
    OffsetDateTime::parse(written, &Rfc3339).map_err(|_| ApiError::Unexpected)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_link(joined: u32, at_most: Option<u32>) -> Link {
        Link {
            id: "link_1".to_owned(),
            purpose: "For Lena".to_owned(),
            token: Some("token".to_owned()),
            joined,
            at_most,
            asks_password: false,
            made_at: OffsetDateTime::UNIX_EPOCH,
            withdrawn_at: None,
        }
    }

    #[test]
    fn a_link_is_full_once_as_many_joined_as_it_was_made_for_and_never_without_a_limit() {
        // expect: full only with a limit reached
        assert!(a_link(1, Some(1)).is_full());
        assert!(!a_link(2, Some(3)).is_full());
        assert!(!a_link(40, None).is_full());
    }
}
