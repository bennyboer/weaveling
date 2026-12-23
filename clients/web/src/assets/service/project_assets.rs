use assets_contract::{AssetDTO, OwnerDTO, ProjectAssetDTO, ProjectAssetsDTO};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use web_sys::AbortSignal;

use crate::assets::model::{Asset, AssetId, AssetInfo, AssetPage, AssetType};
use crate::assets::service::address;
use crate::assets::service::address::{ASSET, ASSETS};
use crate::projects::model::ProjectId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

/// Returns the address of an image's variant at least as wide as asked.
pub fn content(id: &str, width: u32) -> String {
    format!("{ASSETS}/{id}/content?width={width}")
}

fn assets_listing(project: &ProjectId, of_type: Option<AssetType>, after: Option<&str>) -> String {
    address::addressed(
        &format!("{ASSETS}/projects/{}", address::encoded(project.as_str())),
        &[
            ("type", of_type.map(|of_type| of_type.named().to_owned())),
            ("after", after.map(str::to_owned)),
        ],
    )
}

/// Lists a project's assets, the newest first, a page at a time.
/// Given a type, it lists only the assets of that type.
pub async fn assets_in(
    project: &ProjectId,
    of_type: Option<AssetType>,
    after: Option<&str>,
) -> Result<AssetPage, ApiError> {
    let page: ProjectAssetsDTO = http::got(&assets_listing(project, of_type, after), ASSET).await?;
    let assets = page
        .assets
        .into_iter()
        .map(crate::assets::service::project_assets::to_asset)
        .collect::<Result<_, ApiError>>()?;

    Ok(AssetPage {
        items: assets,
        next: page.next,
    })
}

fn to_asset(told: ProjectAssetDTO) -> Result<Asset, ApiError> {
    Ok(Asset {
        uploaded_at: OffsetDateTime::parse(&told.uploaded_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        content_type: told.content_type,
        id: AssetId::from(told.id),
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
        http::sent(Request::post(&copies).halted_by(halted)).await?,
        ASSET,
    )
    .await?;

    Ok(copy.id)
}

/// Tells what is known of one asset to whoever may see it.
pub async fn asset(id: &str) -> Result<AssetInfo, ApiError> {
    let told: AssetDTO = http::got(&format!("{ASSETS}/{id}"), ASSET).await?;

    Ok(crate::assets::service::project_assets::to_asset_info(told))
}

fn to_asset_info(told: AssetDTO) -> AssetInfo {
    AssetInfo {
        project: match told.owner {
            OwnerDTO::Project(project) => Some(project),
            OwnerDTO::Account(_) => None,
        },
        uses: told
            .uses
            .into_iter()
            .map(crate::assets::service::uploads::to_use)
            .collect(),
    }
}

pub async fn delete(id: &AssetId) -> Result<(), ApiError> {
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
    use crate::accounts::model::AccountId;

    fn project_1() -> ProjectId {
        ProjectId::from("project_1".to_owned())
    }

    #[test]
    fn the_assets_of_a_project_are_asked_for_by_their_type_and_from_the_cursor() {
        // expect: every asset of a project, the first page
        assert_eq!(
            assets_listing(&project_1(), None, None),
            "/api/assets/projects/project_1"
        );
        // and: only its images, from a cursor
        assert_eq!(
            assets_listing(&project_1(), Some(AssetType::Image), Some("120.5.asset_1")),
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
        assert!(
            to_asset_info(told(vec![picture_of("account_ada")]))
                .only_as_picture_of(&AccountId::from("account_ada".to_owned()))
        );
        // and: not when it is someone else's, used for more, or used for nothing
        assert!(
            !to_asset_info(told(vec![picture_of("account_bo")]))
                .only_as_picture_of(&AccountId::from("account_ada".to_owned()))
        );
        assert!(
            !to_asset_info(told(vec![
                picture_of("account_ada"),
                AssetUseDTO {
                    purpose: "idea-cover".to_owned(),
                    by: HolderDTO::Account("account_ada".to_owned()),
                },
            ]))
            .only_as_picture_of(&AccountId::from("account_ada".to_owned()))
        );
        assert!(
            !to_asset_info(told(vec![]))
                .only_as_picture_of(&AccountId::from("account_ada".to_owned()))
        );
    }
}
