use assets_contract::{AssetDTO, OwnerDTO, ProjectAssetsDTO, asset_type};
use gloo_net::http::Request;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use web_sys::AbortSignal;

use crate::assets::service::address::{ASSET, ASSETS};
use crate::assets::service::{Holder, Purpose, Use};
use crate::assets::service::{address, uploads};
use crate::http;
use crate::http::ApiError;
use crate::paged::Page;

/// What kind of asset a listing is asked for: the first part of a media type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetType {
    Image,
}

impl AssetType {
    pub(super) fn named(self) -> &'static str {
        match self {
            Self::Image => asset_type::IMAGE,
        }
    }
}

/// Returns the address of an image's variant at least as wide as asked.
pub fn content(id: &str, width: u32) -> String {
    format!("{ASSETS}/{id}/content?width={width}")
}

/// One asset a project holds, with its media type, such as `image/png`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub id: String,
    pub content_type: String,
    pub uploaded_at: OffsetDateTime,
}

/// One page of a project's assets, the newest first.
pub type AssetPage = Page<Asset>;

fn assets_listing(project: &str, of_type: Option<AssetType>, after: Option<&str>) -> String {
    address::addressed(
        &format!("{ASSETS}/projects/{}", address::encoded(project)),
        &[
            ("type", of_type.map(|of_type| of_type.named().to_owned())),
            ("after", after.map(str::to_owned)),
        ],
    )
}

/// Lists a project's assets, the newest first, a page at a time.
/// Given a type, it lists only the assets of that type.
pub async fn assets_in(
    project: &str,
    of_type: Option<AssetType>,
    after: Option<&str>,
) -> Result<AssetPage, ApiError> {
    let page: ProjectAssetsDTO = http::parsed(
        http::sent(Request::get(&assets_listing(project, of_type, after))).await?,
        ASSET,
    )
    .await?;
    let assets = page
        .assets
        .into_iter()
        .map(|asset| {
            Ok(Asset {
                uploaded_at: OffsetDateTime::parse(&asset.uploaded_at, &Rfc3339)
                    .map_err(|_| ApiError::Unexpected)?,
                content_type: asset.content_type,
                id: asset.id,
            })
        })
        .collect::<Result<_, ApiError>>()?;

    Ok(AssetPage {
        items: assets,
        next: page.next,
    })
}

/// Copies an image into a project, and returns the copy's id.
/// Given a signal, the copying stops once the signal is aborted.
pub async fn copy_into(
    image: &str,
    project: &str,
    halted: Option<&AbortSignal>,
) -> Result<String, ApiError> {
    let copies = format!(
        "{ASSETS}/{image}/copies?project={}",
        address::encoded(project)
    );
    let copy: AssetDTO = http::parsed(
        http::sent(Request::post(&copies).abort_signal(halted)).await?,
        ASSET,
    )
    .await?;

    Ok(copy.id)
}

/// What the client is told of one asset: the project that holds it, if one does, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    pub project: Option<String>,
    pub uses: Vec<Use>,
}

impl AssetInfo {
    /// Whether the asset is used for nothing but the given account's picture.
    /// Only then may the account decide to delete it when it shows another picture.
    pub fn only_as_picture_of(&self, account: &str) -> bool {
        matches!(
            self.uses.as_slice(),
            [used] if used.purpose == Purpose::AccountPicture
                && used.by == Holder::Account(account.to_owned())
        )
    }
}

/// Tells what is known of one asset to whoever may see it.
pub async fn asset(id: &str) -> Result<AssetInfo, ApiError> {
    let told: AssetDTO = http::parsed(
        http::sent(Request::get(&format!("{ASSETS}/{id}"))).await?,
        ASSET,
    )
    .await?;

    Ok(info_of(told))
}

fn info_of(told: AssetDTO) -> AssetInfo {
    AssetInfo {
        project: match told.owner {
            OwnerDTO::Project(project) => Some(project),
            OwnerDTO::Account(_) => None,
        },
        uses: told.uses.into_iter().map(uploads::use_read).collect(),
    }
}

pub async fn delete(id: &str) -> Result<(), ApiError> {
    http::checked(
        http::sent(Request::delete(&format!("{ASSETS}/{id}"))).await?,
        ASSET,
    )
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests {

    use assets_contract::{AssetUseDTO, HolderDTO, purpose};

    use super::*;

    #[test]
    fn a_project_s_assets_are_asked_for_by_their_type_and_from_the_cursor() {
        // expect: every asset of a project, the first page
        assert_eq!(
            assets_listing("project_1", None, None),
            "/api/assets/projects/project_1"
        );
        // and: only its images, from a cursor
        assert_eq!(
            assets_listing("project_1", Some(AssetType::Image), Some("120.5.asset_1")),
            "/api/assets/projects/project_1?type=image&after=120.5.asset_1"
        );
    }

    #[test]
    fn an_asset_is_only_a_picture_when_that_is_its_one_use_and_the_account_is_this_one() {
        // given: an asset told with some uses
        let told = |uses: Vec<AssetUseDTO>| AssetDTO {
            id: "asset_1".to_owned(),
            version: 1,
            owner: OwnerDTO::Account("account_ada".to_owned()),
            content_type: "image/jpeg".to_owned(),
            width: 512,
            height: 512,
            widths: vec![96, 192, 384, 512],
            original_size: 40_000,
            total_size: 90_000,
            uses,
        };
        let picture_of = |account: &str| AssetUseDTO {
            purpose: purpose::ACCOUNT_PICTURE.to_owned(),
            by: HolderDTO::Account(account.to_owned()),
        };

        // expect: Ada's picture alone is hers to decide about
        assert!(info_of(told(vec![picture_of("account_ada")])).only_as_picture_of("account_ada"));
        // and: not when it is someone else's, used for more, or used for nothing
        assert!(!info_of(told(vec![picture_of("account_bo")])).only_as_picture_of("account_ada"));
        assert!(
            !info_of(told(vec![
                picture_of("account_ada"),
                AssetUseDTO {
                    purpose: "idea-cover".to_owned(),
                    by: HolderDTO::Account("account_ada".to_owned()),
                },
            ]))
            .only_as_picture_of("account_ada")
        );
        assert!(!info_of(told(vec![])).only_as_picture_of("account_ada"));
    }
}
