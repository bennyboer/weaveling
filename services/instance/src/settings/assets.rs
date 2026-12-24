use std::path::PathBuf;

use thiserror::Error;
use units::UnreadableSize;

use super::{Setting, Settings};
use crate::AssetSettings;

pub const WEAVELING_ASSETS_MOST_EACH_UPLOAD: &str = "WEAVELING_ASSETS_MOST_EACH_UPLOAD";
pub const WEAVELING_ASSETS_MOST_KEPT: &str = "WEAVELING_ASSETS_MOST_KEPT";
pub const WEAVELING_ASSETS_MOST_EACH_ACCOUNT: &str = "WEAVELING_ASSETS_MOST_EACH_ACCOUNT";
pub const WEAVELING_ASSETS_MOST_EACH_PROJECT: &str = "WEAVELING_ASSETS_MOST_EACH_PROJECT";
pub const WEAVELING_ASSETS_FOLDER: &str = "WEAVELING_ASSETS_FOLDER";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; {why}")]
pub struct UnreadableAssets {
    pub setting: Setting,
    pub why: UnfitSize,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnfitSize {
    #[error(transparent)]
    Unreadable(#[from] UnreadableSize),
    #[error("nought; set more than nothing, or leave it out")]
    Nought,
}

impl Settings {
    pub fn assets(&self) -> Result<AssetSettings, UnreadableAssets> {
        let unless_set = AssetSettings::default();

        Ok(AssetSettings {
            most_each_upload: size(self.assets_most_each_upload.as_ref())?
                .unwrap_or(unless_set.most_each_upload),
            most_kept: size(self.assets_most_kept.as_ref())?,
            most_each_account: size(self.assets_most_each_account.as_ref())?
                .unwrap_or(unless_set.most_each_account),
            most_each_project: size(self.assets_most_each_project.as_ref())?,
            folder: self
                .assets_folder
                .as_ref()
                .map(|setting| PathBuf::from(setting.value.trim())),
        })
    }
}

fn size(setting: Option<&Setting>) -> Result<Option<u64>, UnreadableAssets> {
    let Some(setting) = setting else {
        return Ok(None);
    };

    let refused = |why| UnreadableAssets {
        setting: setting.clone(),
        why,
    };
    match units::bytes(&setting.value) {
        Ok(0) => Err(refused(UnfitSize::Nought)),
        Ok(most) => Ok(Some(most)),
        Err(unreadable) => Err(refused(UnfitSize::from(unreadable))),
    }
}
