use thiserror::Error;
use throttling::{HourlyBudget, Share, Unshareable};

use super::{Setting, Settings};
use crate::{MAIL_EACH_HOUR, MAIL_SHARES, MailCaps};

pub const WEAVELING_MAIL_EACH_HOUR: &str = "WEAVELING_MAIL_EACH_HOUR";
pub const WEAVELING_MAIL_SHARES: &str = "WEAVELING_MAIL_SHARES";
pub const WEAVELING_MAIL_INVITATIONS_EACH_HOUR: &str = "WEAVELING_MAIL_INVITATIONS_EACH_HOUR";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to how many mails each hour, a whole number above nought")]
pub struct UnreadableMailCap {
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
    Shares(#[from] UnreadableMailShares),
}

impl Settings {
    pub fn mail_caps(&self) -> Result<MailCaps, UnreadableMailCaps> {
        let unless_set = MailCaps::default();
        let mails =
            crate::settings::mail_caps::each_hour(self.mail_each_hour.as_ref(), MAIL_EACH_HOUR)?;
        let budget = match &self.mail_shares {
            Some(setting) => crate::settings::mail_caps::budget(setting, mails)?,
            None => HourlyBudget::new(mails, unless_set.budget.shares().to_vec())
                .expect("the shares unless set fit any budget"),
        };

        Ok(MailCaps {
            budget,
            invitations_each_hour: crate::settings::mail_caps::each_hour(
                self.mail_invitations_each_hour.as_ref(),
                unless_set.invitations_each_hour,
            )?,
        })
    }
}

fn budget(setting: &Setting, each_hour: u32) -> Result<HourlyBudget, UnreadableMailShares> {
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

    HourlyBudget::new(each_hour, shares).map_err(|why| UnreadableMailShares::Unshareable {
        setting: setting.clone(),
        why,
    })
}

fn each_hour(setting: Option<&Setting>, unless_set: u32) -> Result<u32, UnreadableMailCap> {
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
