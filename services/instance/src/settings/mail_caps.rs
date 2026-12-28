use thiserror::Error;
use throttling::{Budget, Share, Unshareable};

use super::{Setting, Settings};
use crate::{MAIL_MOST, MAIL_PER, MAIL_SHARES, MailCaps};

pub const WEAVELING_MAIL_MOST: &str = "WEAVELING_MAIL_MOST";
pub const WEAVELING_MAIL_PER: &str = "WEAVELING_MAIL_PER";
pub const WEAVELING_MAIL_SHARES: &str = "WEAVELING_MAIL_SHARES";
pub const WEAVELING_MAIL_INVITATIONS_EACH_HOUR: &str = "WEAVELING_MAIL_INVITATIONS_EACH_HOUR";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to how many mails, a whole number above nought")]
pub struct UnreadableMailCap {
    pub setting: Setting,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to a whole number of s, min, h or d, from a second to a day, like 1h")]
pub struct UnreadableMailPer {
    pub setting: Setting,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableMailShares {
    #[error(
        "{setting}, where '{written}' is no share; write each as its name, = and a whole percent, such as codes=30"
    )]
    Unshaped { setting: Setting, written: String },
    #[error("{setting}, where '{name}' is no share; the shares are {known}")]
    Unknown {
        setting: Setting,
        name: String,
        known: String,
    },
    #[error("{setting}: {why}")]
    Unshareable {
        setting: Setting,
        #[source]
        why: Unshareable,
    },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UnreadableMailCaps {
    #[error(transparent)]
    Cap(#[from] UnreadableMailCap),
    #[error(transparent)]
    Per(#[from] UnreadableMailPer),
    #[error(transparent)]
    Shares(#[from] UnreadableMailShares),
}

impl Settings {
    pub fn mail_caps(&self) -> Result<MailCaps, UnreadableMailCaps> {
        let unless_set = MailCaps::default();
        let mails = crate::settings::mail_caps::how_many(self.mail_most.as_ref(), MAIL_MOST)?;
        let per = crate::settings::mail_caps::per(self.mail_per.as_ref())?;
        let budget = match &self.mail_shares {
            Some(setting) => crate::settings::mail_caps::budget(setting, mails, per)?,
            None => Budget::new(mails, per, unless_set.budget.shares().to_vec())
                .expect("the shares unless set fit any budget of a day at most"),
        };

        Ok(MailCaps {
            budget,
            invitations_each_hour: crate::settings::mail_caps::how_many(
                self.mail_invitations_each_hour.as_ref(),
                unless_set.invitations_each_hour,
            )?,
        })
    }
}

fn budget(
    setting: &Setting,
    mails: u32,
    per: time::Duration,
) -> Result<Budget, UnreadableMailShares> {
    let mut shares = Vec::new();
    for written in setting
        .value
        .split(',')
        .map(str::trim)
        .filter(|written| !written.is_empty())
    {
        let unshaped = || UnreadableMailShares::Unshaped {
            setting: setting.clone(),
            written: written.to_owned(),
        };
        let (name, percent) = written.split_once('=').ok_or_else(unshaped)?;
        let name = name.trim();
        let percent = percent
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|percent| *percent <= 100)
            .ok_or_else(unshaped)?;
        if !MAIL_SHARES.contains(&name) {
            return Err(UnreadableMailShares::Unknown {
                setting: setting.clone(),
                name: name.to_owned(),
                known: MAIL_SHARES.join(", "),
            });
        }
        shares.push(Share {
            name: name.to_owned(),
            percent,
        });
    }

    Budget::new(mails, per, shares).map_err(|why| UnreadableMailShares::Unshareable {
        setting: setting.clone(),
        why,
    })
}

/// How long the budget is counted over: from a second to a day, as tries are forgotten after a day.
fn per(setting: Option<&Setting>) -> Result<time::Duration, UnreadableMailPer> {
    let Some(setting) = setting else {
        return Ok(MAIL_PER);
    };

    units::duration(&setting.value)
        .ok()
        .and_then(|per| time::Duration::try_from(per).ok())
        .filter(|per| *per >= time::Duration::SECOND && *per <= throttling::Tries::FORGOTTEN_AFTER)
        .ok_or_else(|| UnreadableMailPer {
            setting: setting.clone(),
        })
}

fn how_many(setting: Option<&Setting>, unless_set: u32) -> Result<u32, UnreadableMailCap> {
    let Some(setting) = setting else {
        return Ok(unless_set);
    };

    match setting
        .value
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|most| *most > 0)
    {
        Some(most) => Ok(most),
        None => Err(UnreadableMailCap {
            setting: setting.clone(),
        }),
    }
}
