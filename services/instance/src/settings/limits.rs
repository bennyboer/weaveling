use std::str::FromStr;

use limits::{RateLimit, TriesLimit};
use thiserror::Error;

use super::{Setting, Settings, UnfitSize};
use crate::{InstanceLimits, InstanceTries};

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
pub const WEAVELING_LIMITS_SCENES_EACH_PROJECT: &str = "WEAVELING_LIMITS_SCENES_EACH_PROJECT";
pub const WEAVELING_LIMITS_READING_COPIES_EACH_PROJECT: &str =
    "WEAVELING_LIMITS_READING_COPIES_EACH_PROJECT";
pub const WEAVELING_LIMITS_EACH_IP_ADDRESS_MOST: &str = "WEAVELING_LIMITS_EACH_IP_ADDRESS_MOST";
pub const WEAVELING_LIMITS_EACH_IP_ADDRESS_PER: &str = "WEAVELING_LIMITS_EACH_IP_ADDRESS_PER";
pub const WEAVELING_LIMITS_TRIES_SIGNING_IN: &str = "WEAVELING_LIMITS_TRIES_SIGNING_IN";
pub const WEAVELING_LIMITS_TRIES_SENDING_CODES: &str = "WEAVELING_LIMITS_TRIES_SENDING_CODES";
pub const WEAVELING_LIMITS_TRIES_CHECKING_SECOND_FACTOR: &str =
    "WEAVELING_LIMITS_TRIES_CHECKING_SECOND_FACTOR";
pub const WEAVELING_LIMITS_TRIES_CONFIRMING_PASSWORD: &str =
    "WEAVELING_LIMITS_TRIES_CONFIRMING_PASSWORD";
pub const WEAVELING_LIMITS_TRIES_GUESSING_CODES: &str = "WEAVELING_LIMITS_TRIES_GUESSING_CODES";
pub const WEAVELING_LIMITS_TRIES_ASKING_FOR_ADDRESS_LINKS: &str =
    "WEAVELING_LIMITS_TRIES_ASKING_FOR_ADDRESS_LINKS";
pub const WEAVELING_LIMITS_TRIES_INVITING_AN_ADDRESS: &str =
    "WEAVELING_LIMITS_TRIES_INVITING_AN_ADDRESS";
pub const WEAVELING_LIMITS_TRIES_GUEST_PASSWORDS: &str = "WEAVELING_LIMITS_TRIES_GUEST_PASSWORDS";
pub const WEAVELING_LIMITS_TRIES_MAILING_JOINED_LINKS: &str =
    "WEAVELING_LIMITS_TRIES_MAILING_JOINED_LINKS";
pub const WEAVELING_LIMITS_TRIES_MAILING_OWN_LINKS_AGAIN: &str =
    "WEAVELING_LIMITS_TRIES_MAILING_OWN_LINKS_AGAIN";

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
            starting_projects: crate::settings::limits::rate_limit(
                self.limits_starting_projects_most.as_ref(),
                self.limits_starting_projects_per.as_ref(),
                unless_set.starting_projects,
            )?,
            making_reading_copies: crate::settings::limits::rate_limit(
                self.limits_making_reading_copies_most.as_ref(),
                self.limits_making_reading_copies_per.as_ref(),
                unless_set.making_reading_copies,
            )?,
            uploading: crate::settings::limits::rate_limit(
                self.limits_uploading_most.as_ref(),
                self.limits_uploading_per.as_ref(),
                unless_set.uploading,
            )?,
            giving_feedback: crate::settings::limits::rate_limit(
                self.limits_giving_feedback_most.as_ref(),
                self.limits_giving_feedback_per.as_ref(),
                unless_set.giving_feedback,
            )?,
            inviting: crate::settings::limits::rate_limit(
                self.limits_inviting_most.as_ref(),
                self.limits_inviting_per.as_ref(),
                unless_set.inviting,
            )?,
            scenes_each_project: crate::settings::limits::how_many(
                self.limits_scenes_each_project.as_ref(),
                unless_set.scenes_each_project,
            )?,
            reading_copies_each_project: crate::settings::limits::how_many(
                self.limits_reading_copies_each_project.as_ref(),
                unless_set.reading_copies_each_project,
            )?,
            each_ip_address: crate::settings::limits::rate_limit(
                self.limits_each_ip_address_most.as_ref(),
                self.limits_each_ip_address_per.as_ref(),
                unless_set.each_ip_address,
            )?,
            tries: InstanceTries {
                signing_in: crate::settings::limits::free(
                    self.limits_tries_signing_in.as_ref(),
                    unless_set.tries.signing_in,
                )?,
                sending_codes: crate::settings::limits::free(
                    self.limits_tries_sending_codes.as_ref(),
                    unless_set.tries.sending_codes,
                )?,
                checking_second_factor: crate::settings::limits::free(
                    self.limits_tries_checking_second_factor.as_ref(),
                    unless_set.tries.checking_second_factor,
                )?,
                confirming_password: crate::settings::limits::free(
                    self.limits_tries_confirming_password.as_ref(),
                    unless_set.tries.confirming_password,
                )?,
                guessing_codes: crate::settings::limits::free(
                    self.limits_tries_guessing_codes.as_ref(),
                    unless_set.tries.guessing_codes,
                )?,
                asking_for_address_links: crate::settings::limits::free(
                    self.limits_tries_asking_for_address_links.as_ref(),
                    unless_set.tries.asking_for_address_links,
                )?,
                inviting_an_address: crate::settings::limits::free(
                    self.limits_tries_inviting_an_address.as_ref(),
                    unless_set.tries.inviting_an_address,
                )?,
                guest_passwords: crate::settings::limits::free(
                    self.limits_tries_guest_passwords.as_ref(),
                    unless_set.tries.guest_passwords,
                )?,
                mailing_joined_links: crate::settings::limits::free(
                    self.limits_tries_mailing_joined_links.as_ref(),
                    unless_set.tries.mailing_joined_links,
                )?,
                mailing_own_links_again: crate::settings::limits::free(
                    self.limits_tries_mailing_own_links_again.as_ref(),
                    unless_set.tries.mailing_own_links_again,
                )?,
            },
        })
    }
}

fn rate_limit(
    most: Option<&Setting>,
    per: Option<&Setting>,
    unless_set: RateLimit,
) -> Result<RateLimit, UnreadableLimits> {
    Ok(RateLimit {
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

fn free(setting: Option<&Setting>, unless_set: TriesLimit) -> Result<TriesLimit, UnreadableLimits> {
    Ok(TriesLimit {
        free: crate::settings::limits::how_many(setting, unless_set.free)?,
        ..unless_set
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
