use std::str::FromStr;

use thiserror::Error;
use throttling::Allowance;

use super::{Setting, Settings, UnfitSize};
use crate::InstanceLimits;

pub const WEAVELING_LIMITS_LARGEST_REQUEST: &str = "WEAVELING_LIMITS_LARGEST_REQUEST";
pub const WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT: &str = "WEAVELING_LIMITS_PROJECTS_EACH_ACCOUNT";
pub const WEAVELING_LIMITS_STARTING_PROJECTS_MOST: &str = "WEAVELING_LIMITS_STARTING_PROJECTS_MOST";
pub const WEAVELING_LIMITS_STARTING_PROJECTS_PER: &str = "WEAVELING_LIMITS_STARTING_PROJECTS_PER";
pub const WEAVELING_LIMITS_MAKING_READING_COPIES_MOST: &str =
    "WEAVELING_LIMITS_MAKING_READING_COPIES_MOST";
pub const WEAVELING_LIMITS_MAKING_READING_COPIES_PER: &str =
    "WEAVELING_LIMITS_MAKING_READING_COPIES_PER";
pub const WEAVELING_LIMITS_UPLOADING_MOST: &str = "WEAVELING_LIMITS_UPLOADING_MOST";
pub const WEAVELING_LIMITS_UPLOADING_PER: &str = "WEAVELING_LIMITS_UPLOADING_PER";
pub const WEAVELING_LIMITS_GIVING_FEEDBACK_MOST: &str = "WEAVELING_LIMITS_GIVING_FEEDBACK_MOST";
pub const WEAVELING_LIMITS_GIVING_FEEDBACK_PER: &str = "WEAVELING_LIMITS_GIVING_FEEDBACK_PER";
pub const WEAVELING_LIMITS_INVITING_MOST: &str = "WEAVELING_LIMITS_INVITING_MOST";
pub const WEAVELING_LIMITS_INVITING_PER: &str = "WEAVELING_LIMITS_INVITING_PER";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableLimits {
    #[error("{setting}; {why}")]
    Size { setting: Setting, why: UnfitSize },
    #[error("{setting}; set it to how many, a whole number above nought")]
    Most { setting: Setting },
    #[error(
        "{setting}; set it to a whole number of s, min, h or d, from a second to a day, like 1h"
    )]
    Per { setting: Setting },
}

impl Settings {
    pub fn limits(&self) -> Result<InstanceLimits, UnreadableLimits> {
        let unless_set = InstanceLimits::default();

        Ok(InstanceLimits {
            largest_request: crate::settings::limits::size(
                self.limits_largest_request.as_ref(),
                unless_set.largest_request,
            )?,
            projects_each_account: crate::settings::limits::how_many(
                self.limits_projects_each_account.as_ref(),
                unless_set.projects_each_account,
            )?,
            starting_projects: crate::settings::limits::allowance(
                self.limits_starting_projects_most.as_ref(),
                self.limits_starting_projects_per.as_ref(),
                unless_set.starting_projects,
            )?,
            making_reading_copies: crate::settings::limits::allowance(
                self.limits_making_reading_copies_most.as_ref(),
                self.limits_making_reading_copies_per.as_ref(),
                unless_set.making_reading_copies,
            )?,
            uploading: crate::settings::limits::allowance(
                self.limits_uploading_most.as_ref(),
                self.limits_uploading_per.as_ref(),
                unless_set.uploading,
            )?,
            giving_feedback: crate::settings::limits::allowance(
                self.limits_giving_feedback_most.as_ref(),
                self.limits_giving_feedback_per.as_ref(),
                unless_set.giving_feedback,
            )?,
            inviting: crate::settings::limits::allowance(
                self.limits_inviting_most.as_ref(),
                self.limits_inviting_per.as_ref(),
                unless_set.inviting,
            )?,
        })
    }
}

fn allowance(
    most: Option<&Setting>,
    per: Option<&Setting>,
    unless_set: Allowance,
) -> Result<Allowance, UnreadableLimits> {
    Ok(Allowance {
        most: crate::settings::limits::how_many(most, unless_set.most)?,
        per: match per {
            Some(setting) => {
                crate::settings::stretch::of(setting).ok_or_else(|| UnreadableLimits::Per {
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
) -> Result<T, UnreadableLimits> {
    let Some(setting) = setting else {
        return Ok(unless_set);
    };

    setting
        .value
        .trim()
        .parse::<T>()
        .ok()
        .filter(|most| *most > T::default())
        .ok_or_else(|| UnreadableLimits::Most {
            setting: setting.clone(),
        })
}

fn size(setting: Option<&Setting>, unless_set: usize) -> Result<usize, UnreadableLimits> {
    let Some(setting) = setting else {
        return Ok(unless_set);
    };

    let refused = |why| UnreadableLimits::Size {
        setting: setting.clone(),
        why,
    };
    match units::bytes(&setting.value) {
        Ok(0) => Err(refused(UnfitSize::Nought)),
        Ok(most) => Ok(usize::try_from(most).unwrap_or(usize::MAX)),
        Err(unreadable) => Err(refused(UnfitSize::from(unreadable))),
    }
}
