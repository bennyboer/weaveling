use std::str::FromStr;

use thiserror::Error;
use throttling::Allowance;

use super::{Setting, Settings};
use crate::EachAccount;

pub const WEAVELING_EACH_ACCOUNT_PROJECTS: &str = "WEAVELING_EACH_ACCOUNT_PROJECTS";
pub const WEAVELING_EACH_ACCOUNT_STARTING_PROJECTS_MOST: &str =
    "WEAVELING_EACH_ACCOUNT_STARTING_PROJECTS_MOST";
pub const WEAVELING_EACH_ACCOUNT_STARTING_PROJECTS_PER: &str =
    "WEAVELING_EACH_ACCOUNT_STARTING_PROJECTS_PER";
pub const WEAVELING_EACH_ACCOUNT_MAKING_READING_COPIES_MOST: &str =
    "WEAVELING_EACH_ACCOUNT_MAKING_READING_COPIES_MOST";
pub const WEAVELING_EACH_ACCOUNT_MAKING_READING_COPIES_PER: &str =
    "WEAVELING_EACH_ACCOUNT_MAKING_READING_COPIES_PER";
pub const WEAVELING_EACH_ACCOUNT_UPLOADING_MOST: &str = "WEAVELING_EACH_ACCOUNT_UPLOADING_MOST";
pub const WEAVELING_EACH_ACCOUNT_UPLOADING_PER: &str = "WEAVELING_EACH_ACCOUNT_UPLOADING_PER";
pub const WEAVELING_EACH_ACCOUNT_GIVING_FEEDBACK_MOST: &str =
    "WEAVELING_EACH_ACCOUNT_GIVING_FEEDBACK_MOST";
pub const WEAVELING_EACH_ACCOUNT_GIVING_FEEDBACK_PER: &str =
    "WEAVELING_EACH_ACCOUNT_GIVING_FEEDBACK_PER";
pub const WEAVELING_EACH_ACCOUNT_INVITING_MOST: &str = "WEAVELING_EACH_ACCOUNT_INVITING_MOST";
pub const WEAVELING_EACH_ACCOUNT_INVITING_PER: &str = "WEAVELING_EACH_ACCOUNT_INVITING_PER";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableEachAccount {
    #[error("{setting}; set it to how many, a whole number above nought")]
    Most { setting: Setting },
    #[error(
        "{setting}; set it to a whole number of s, min, h or d, from a second to a day, like 1h"
    )]
    Per { setting: Setting },
}

impl Settings {
    pub fn each_account(&self) -> Result<EachAccount, UnreadableEachAccount> {
        let unless_set = EachAccount::default();

        Ok(EachAccount {
            projects: crate::settings::each_account::how_many(
                self.each_account_projects.as_ref(),
                unless_set.projects,
            )?,
            starting_projects: crate::settings::each_account::allowance(
                self.each_account_starting_projects_most.as_ref(),
                self.each_account_starting_projects_per.as_ref(),
                unless_set.starting_projects,
            )?,
            making_reading_copies: crate::settings::each_account::allowance(
                self.each_account_making_reading_copies_most.as_ref(),
                self.each_account_making_reading_copies_per.as_ref(),
                unless_set.making_reading_copies,
            )?,
            uploading: crate::settings::each_account::allowance(
                self.each_account_uploading_most.as_ref(),
                self.each_account_uploading_per.as_ref(),
                unless_set.uploading,
            )?,
            giving_feedback: crate::settings::each_account::allowance(
                self.each_account_giving_feedback_most.as_ref(),
                self.each_account_giving_feedback_per.as_ref(),
                unless_set.giving_feedback,
            )?,
            inviting: crate::settings::each_account::allowance(
                self.each_account_inviting_most.as_ref(),
                self.each_account_inviting_per.as_ref(),
                unless_set.inviting,
            )?,
        })
    }
}

fn allowance(
    most: Option<&Setting>,
    per: Option<&Setting>,
    unless_set: Allowance,
) -> Result<Allowance, UnreadableEachAccount> {
    Ok(Allowance {
        most: crate::settings::each_account::how_many(most, unless_set.most)?,
        per: match per {
            Some(setting) => {
                crate::settings::stretch::of(setting).ok_or_else(|| UnreadableEachAccount::Per {
                    setting: setting.clone(),
                })?
            }
            None => unless_set.per,
        },
    })
}

fn how_many<T: FromStr + Default + PartialOrd>(
    setting: Option<&Setting>,
    unless_set: T,
) -> Result<T, UnreadableEachAccount> {
    let Some(setting) = setting else {
        return Ok(unless_set);
    };

    setting
        .value
        .trim()
        .parse::<T>()
        .ok()
        .filter(|most| *most > T::default())
        .ok_or_else(|| UnreadableEachAccount::Most {
            setting: setting.clone(),
        })
}
