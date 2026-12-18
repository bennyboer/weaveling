use assets_contract::{
    AssetDTO, AssetUseDTO, HolderDTO, OwnerDTO, UploadDTO, UploadLimitsDTO, UploadsDTO, UsageDTO,
    bound, purpose, refused, sort,
};
use gloo_net::http::Request;
use js_sys::Uint8Array;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, File};

use crate::assets::service::AssetType;
use crate::assets::service::address;
use crate::assets::service::address::{ASSET, ASSETS};
use crate::http;
use crate::http::{ApiError, Particular, Refusal};
use crate::paged::Page;
use crate::scenes::model::SceneId;

const USAGE: &str = "/api/assets/usage";
const LIMITS: &str = "/api/assets/limits";

/// The order of one's uploads: the newest first, or the largest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadsSorted {
    Newest,
    Largest,
}

impl UploadsSorted {
    pub fn named(self) -> &'static str {
        match self {
            Self::Newest => sort::NEWEST,
            Self::Largest => sort::LARGEST,
        }
    }

    pub fn of(named: &str) -> Option<Self> {
        match named {
            sort::NEWEST => Some(Self::Newest),
            sort::LARGEST => Some(Self::Largest),
            _ => None,
        }
    }
}

/// What an upload is used for.
/// `Other` stands for a purpose this client does not know yet, told by a newer server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    AccountPicture,
    SceneImage,
    Other,
}

impl Purpose {
    fn of(named: &str) -> Self {
        match named {
            purpose::ACCOUNT_PICTURE => Self::AccountPicture,
            purpose::SCENE_IMAGE => Self::SceneImage,
            _ => Self::Other,
        }
    }
}

/// What holds an upload in use: an account, as its picture, or a scene, in its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Account(String),
    Scene(SceneId),
    ReadingCopy(String),
}

/// One use of an upload: what it is used for, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub purpose: Purpose,
    pub by: Holder,
}

/// One of the signed-in account's uploads.
/// `project` is missing for the account's own images, and `project_name` also when the name is not known.
/// `uses` says what the upload is used for. An upload in use cannot be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub id: String,
    pub content_type: String,
    pub project: Option<String>,
    pub project_name: Option<String>,
    pub total_size: u64,
    pub uploaded_at: OffsetDateTime,
    pub deletable: bool,
    pub uses: Vec<Use>,
}

/// One page of uploads.
pub type UploadPage = Page<Upload>;

/// How much storage the account's uploads use, and its limit, if it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Usage {
    pub used: u64,
    pub most: Option<u64>,
}

fn listing(sorted: UploadsSorted, of_type: Option<AssetType>, after: Option<&str>) -> String {
    address::addressed(
        ASSETS,
        &[
            ("sort", Some(sorted.named().to_owned())),
            ("type", of_type.map(|of_type| of_type.named().to_owned())),
            ("after", after.map(str::to_owned)),
        ],
    )
}

fn read(told: UploadDTO) -> Result<Upload, ApiError> {
    Ok(Upload {
        project: match told.owner {
            OwnerDTO::Project(project) => Some(project),
            OwnerDTO::Account(_) => None,
        },
        project_name: told.project_name,
        total_size: told.total_size,
        uploaded_at: OffsetDateTime::parse(&told.uploaded_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        deletable: told.deletable,
        content_type: told.content_type,
        uses: told.uses.into_iter().map(use_read).collect(),
        id: told.id,
    })
}

pub(super) fn use_read(used: AssetUseDTO) -> Use {
    Use {
        purpose: Purpose::of(&used.purpose),
        by: match used.by {
            HolderDTO::Account(account) => Holder::Account(account),
            HolderDTO::Scene(scene) => Holder::Scene(SceneId::from(scene)),
            HolderDTO::ReadingCopy(copy) => Holder::ReadingCopy(copy),
        },
    }
}

/// Lists everything the signed-in account uploaded, a page at a time.
/// Given a type, it lists only the uploads of that type.
pub async fn uploads(
    sorted: UploadsSorted,
    of_type: Option<AssetType>,
    after: Option<&str>,
) -> Result<UploadPage, ApiError> {
    let page: UploadsDTO = http::parsed(
        http::sent(Request::get(&listing(sorted, of_type, after))).await?,
        ASSET,
    )
    .await?;

    Ok(UploadPage {
        items: page
            .uploads
            .into_iter()
            .map(read)
            .collect::<Result<_, _>>()?,
        next: page.next,
    })
}

pub async fn usage() -> Result<Usage, ApiError> {
    let told: UsageDTO = http::parsed(http::sent(Request::get(USAGE)).await?, ASSET).await?;

    Ok(Usage {
        used: told.used,
        most: told.most,
    })
}

/// Uploads an image as the signed-in account's own, and returns the new asset's id.
pub async fn upload_own(bytes: &[u8]) -> Result<String, ApiError> {
    let uploaded: AssetDTO =
        http::parsed(http::sent_bytes(Request::post(ASSETS), bytes).await?, ASSET).await?;

    Ok(uploaded.id)
}

/// Uploads an image file into a project, and returns the new asset's id.
/// Every member who may read the project may see it.
/// `watched` is told how far the upload got. Given a signal, the upload stops once the signal is aborted.
pub async fn upload_into(
    project: &str,
    file: &File,
    watched: impl Fn(f64) + 'static,
    halted: Option<&AbortSignal>,
) -> Result<String, ApiError> {
    let buffer = JsFuture::from(file.array_buffer())
        .await
        .map_err(|_| ApiError::Unexpected)?;
    let into = format!("{ASSETS}?project={}", address::encoded(project));
    let uploaded: AssetDTO = http::parsed(
        http::posted_watched(&into, &Uint8Array::new(&buffer).to_vec(), watched, halted).await?,
        ASSET,
    )
    .await?;

    Ok(uploaded.id)
}

/// Image files to upload into a project, and whom they tell how they go.
/// Each file is known by its place in `files`.
/// Given a signal, the uploads stop once it is aborted.
pub struct ProjectUploads<Progressed, Finished>
where
    Progressed: Fn(usize, f64) + Clone + 'static,
    Finished: Fn(usize, Result<String, ApiError>),
{
    pub project: String,
    pub files: Vec<File>,
    pub halted: Option<AbortSignal>,
    pub progressed: Progressed,
    pub finished: Finished,
}

/// Uploads image files into a project, one after the other, telling how each goes by its place in `files`.
/// A file larger than an upload may be is refused at once, before anything is sent; the others are uploaded in turn.
/// `progressed` is told how far a file got, `finished` the new asset's id or why the file was refused.
/// Given a signal, the uploads stop once it is aborted, and nothing more is told.
pub async fn upload_each_into(
    uploads: ProjectUploads<
        impl Fn(usize, f64) + Clone + 'static,
        impl Fn(usize, Result<String, ApiError>),
    >,
) {
    let ProjectUploads {
        project,
        files,
        halted,
        progressed,
        finished,
    } = uploads;
    let most = most_each_upload().await.ok().flatten();
    let mut queued = Vec::new();
    for (nth, file) in files.into_iter().enumerate() {
        if let Some(most) = most
            && file.size() > most as f64
        {
            finished(nth, Err(too_large(most)));
            continue;
        }

        queued.push((nth, file));
    }
    for (nth, file) in queued {
        if halted.as_ref().is_some_and(AbortSignal::aborted) {
            return;
        }
        let progressed = progressed.clone();
        let told = upload_into(
            &project,
            &file,
            move |fraction| progressed(nth, fraction),
            halted.as_ref(),
        )
        .await;
        if halted.as_ref().is_some_and(AbortSignal::aborted) {
            return;
        }
        finished(nth, told);
    }
}

/// The same refusal the server gives for an upload past its limit, told before anything is sent.
fn too_large(most: u64) -> ApiError {
    ApiError::Rejected(Refusal {
        kind: Some(refused::LIMIT_REACHED.to_owned()),
        detail: String::new(),
        particulars: vec![
            (
                "bound".to_owned(),
                Particular::Text(bound::UPLOAD.to_owned()),
            ),
            (
                "most".to_owned(),
                Particular::Count(i64::try_from(most).unwrap_or(i64::MAX)),
            ),
        ],
    })
}

/// The most a single upload may be, in bytes, or nothing if there is no such limit.
pub async fn most_each_upload() -> Result<Option<u64>, ApiError> {
    let limits: UploadLimitsDTO =
        http::parsed(http::sent(Request::get(LIMITS)).await?, "limits").await?;

    Ok(limits.each_upload)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn uploads_are_asked_for_in_their_order_and_from_the_cursor() {
        // expect: the first page in the order asked
        assert_eq!(
            listing(UploadsSorted::Newest, None, None),
            "/api/assets?sort=newest"
        );
        // and: the next page from its cursor
        assert_eq!(
            listing(UploadsSorted::Largest, None, Some("120.5.asset_1")),
            "/api/assets?sort=largest&after=120.5.asset_1"
        );
        // and: only images, when asked for
        assert_eq!(
            listing(
                UploadsSorted::Newest,
                Some(AssetType::Image),
                Some("120.5.asset_1")
            ),
            "/api/assets?sort=newest&type=image&after=120.5.asset_1"
        );
    }

    #[test]
    fn an_upload_into_a_project_names_it_and_one_s_own_names_none() {
        // given: an upload into a project and one of the account's own
        let told = |owner: OwnerDTO| UploadDTO {
            id: "asset_1".to_owned(),
            owner,
            project_name: None,
            content_type: "image/png".to_owned(),
            width: 64,
            height: 64,
            total_size: 2_048,
            uploaded_at: "2026-11-13T10:00:00Z".to_owned(),
            deletable: true,
            uses: Vec::new(),
        };

        // expect: the project is read from the one, and none from the other
        assert_eq!(
            read(told(OwnerDTO::Project("project_1".to_owned())))
                .expect("a readable upload")
                .project,
            Some("project_1".to_owned())
        );
        assert_eq!(
            read(told(OwnerDTO::Account("account_ada".to_owned())))
                .expect("a readable upload")
                .project,
            None
        );
    }

    #[test]
    fn an_upload_s_uses_are_read_with_what_holds_them_and_a_purpose_unknown_here_is_kept_as_other()
    {
        // given: an upload used as a picture, in a scene, and for something this client does not know
        let told = UploadDTO {
            id: "asset_1".to_owned(),
            owner: OwnerDTO::Account("account_ada".to_owned()),
            project_name: None,
            content_type: "image/png".to_owned(),
            width: 64,
            height: 64,
            total_size: 2_048,
            uploaded_at: "2026-11-13T10:00:00Z".to_owned(),
            deletable: false,
            uses: vec![
                AssetUseDTO {
                    purpose: "account-picture".to_owned(),
                    by: HolderDTO::Account("account_ada".to_owned()),
                },
                AssetUseDTO {
                    purpose: "scene-image".to_owned(),
                    by: HolderDTO::Scene("scene_dawn".to_owned()),
                },
                AssetUseDTO {
                    purpose: "idea-cover".to_owned(),
                    by: HolderDTO::Account("account_ada".to_owned()),
                },
            ],
        };

        // expect: every use is read with what holds it, the unknown one as another purpose
        assert_eq!(
            read(told).expect("a readable upload").uses,
            vec![
                Use {
                    purpose: Purpose::AccountPicture,
                    by: Holder::Account("account_ada".to_owned()),
                },
                Use {
                    purpose: Purpose::SceneImage,
                    by: Holder::Scene(SceneId::from("scene_dawn".to_owned())),
                },
                Use {
                    purpose: Purpose::Other,
                    by: Holder::Account("account_ada".to_owned()),
                },
            ]
        );
    }

    #[test]
    fn a_sort_reads_back_from_its_name() {
        // expect: each sort survives its name
        for sorted in [UploadsSorted::Newest, UploadsSorted::Largest] {
            assert_eq!(UploadsSorted::of(sorted.named()), Some(sorted));
        }
        assert_eq!(UploadsSorted::of("oldest"), None);
    }
}
