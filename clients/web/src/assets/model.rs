use assets_contract::{asset_type, purpose, sort};
use time::OffsetDateTime;
use web_sys::{AbortSignal, File};

use crate::accounts::model::AccountId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::Page;

crate::shared::ids::id! {
    /// Names an asset, such as an uploaded image.
    AssetId
}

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

/// One asset a project holds, with its media type, such as `image/png`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub id: AssetId,
    pub content_type: String,
    pub uploaded_at: OffsetDateTime,
}

/// One page of a project's assets, the newest first.
pub type AssetPage = Page<Asset>;

/// What the client is told of one asset: the project that holds it, if one does, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    pub project: Option<String>,
    pub uses: Vec<Use>,
}

impl AssetInfo {
    /// Whether the asset is used for nothing but the given account's picture.
    /// Only then may the account decide to delete it when it shows another picture.
    pub fn only_as_picture_of(&self, account: &AccountId) -> bool {
        matches!(
            self.uses.as_slice(),
            [used] if used.purpose == Purpose::AccountPicture
                && used.by == Holder::Account(account.clone())
        )
    }
}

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
    pub(super) fn of(named: &str) -> Self {
        match named {
            purpose::ACCOUNT_PICTURE => Self::AccountPicture,
            purpose::SCENE_IMAGE => Self::SceneImage,
            _ => Self::Other,
        }
    }
}

/// What holds an upload in use: an account, as its picture, a scene, in its text,
/// or a reading copy, in the text it keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Account(AccountId),
    Scene(SceneId),
    ReadingCopy(ReadingCopyId),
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
    pub id: AssetId,
    pub content_type: String,
    pub project: Option<ProjectId>,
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

/// How much storage one account uses, as an operator sees it.
/// `name` and `email` are missing if the assets feature never heard them.
/// `most` is the account's own limit if `own_limit`, or else the default limit for accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountStorage {
    pub account: AccountId,
    pub name: Option<String>,
    pub email: Option<String>,
    pub used: u64,
    pub most: Option<u64>,
    pub own_limit: bool,
}

/// One page of accounts, the ones using the most first.
pub type AccountsPage = Page<AccountStorage>;

/// An owner of a project, with name and email if the assets feature heard them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectOwner {
    pub account: AccountId,
    pub name: Option<String>,
    pub email: Option<String>,
}

/// How much storage one project uses, its limit, and its owners, as an operator sees it.
/// `name` is missing if the assets feature never heard it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectStorage {
    pub project: ProjectId,
    pub name: Option<String>,
    pub used: u64,
    pub most: Option<u64>,
    pub owners: Vec<ProjectOwner>,
}

/// One page of projects, the ones using the most first.
pub type ProjectsPage = Page<ProjectStorage>;
