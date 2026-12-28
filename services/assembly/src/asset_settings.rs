use std::path::PathBuf;

use assets_wiring::{Keeping, Limits};

use crate::Accounts;

const MEGABYTE: u64 = 1024 * 1024;
const MOST_EACH_UPLOAD_UNLESS_SET: u64 = 20 * MEGABYTE;
const MOST_EACH_ACCOUNT_UNLESS_SET: u64 = 1024 * MEGABYTE;

/// How much storage the instance allows for images and other assets, and where it stores them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetSettings {
    /// The largest size of one upload, in bytes.
    pub most_each_upload: u64,
    /// The most storage all assets together may use, in bytes.
    /// There is no limit unless it is set.
    pub most_kept: Option<u64>,
    /// The most storage an account's uploads may use together, in bytes, wherever they went.
    /// It applies only when there are accounts.
    pub most_each_account: u64,
    /// The most storage a project's assets may use together, in bytes.
    /// There is no limit unless it is set.
    pub most_each_project: Option<u64>,
    /// A folder the operator chose for storing assets.
    /// It is used instead of the database or the default folder of the local data.
    pub folder: Option<PathBuf>,
}

impl Default for AssetSettings {
    fn default() -> Self {
        Self {
            most_each_upload: MOST_EACH_UPLOAD_UNLESS_SET,
            most_kept: None,
            most_each_account: MOST_EACH_ACCOUNT_UNLESS_SET,
            most_each_project: None,
            folder: None,
        }
    }
}

impl AssetSettings {
    /// The limits the assets are kept to.
    /// An account is held to its limit only when there are accounts.
    pub fn keeping(&self, accounts: Accounts) -> Keeping {
        Keeping {
            limits: Limits {
                each_upload: Some(self.most_each_upload),
                instance: self.most_kept,
                each_account: match accounts {
                    Accounts::On => Some(self.most_each_account),
                    Accounts::Off => None,
                },
                each_project: self.most_each_project,
            },
            folder: self.folder.clone(),
            uploading: assets_core::UPLOADING_ALLOWED,
        }
    }
}
