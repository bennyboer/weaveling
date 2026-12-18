/// How the addresses of the assets feature are built.
mod address;
/// The assets a project holds, and what is told of one asset.
mod project_assets;
/// The storage an operator oversees: of the instance, its accounts and its projects.
mod storage;
/// What the signed-in account uploads, and how much storage it uses.
mod uploads;

pub use project_assets::{AssetType, asset, assets_in, content, copy_into, delete};
pub use storage::{
    AccountStorage, ProjectOwner, ProjectStorage, accounts, give_limit, instance, projects,
    take_back_limit,
};
pub use uploads::{
    Holder, ProjectUploads, Purpose, Upload, UploadsSorted, Usage, Use, upload_each_into,
    upload_own, uploads, usage,
};
