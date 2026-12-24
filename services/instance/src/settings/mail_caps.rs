use thiserror::Error;

use super::{Setting, Settings};
use crate::MailCaps;

pub const WEAVELING_MAIL_ANYONE_EACH_HOUR: &str = "WEAVELING_MAIL_ANYONE_EACH_HOUR";
pub const WEAVELING_MAIL_INVITATIONS_EACH_HOUR: &str = "WEAVELING_MAIL_INVITATIONS_EACH_HOUR";
pub const WEAVELING_MAIL_GUEST_LINKS_EACH_HOUR: &str = "WEAVELING_MAIL_GUEST_LINKS_EACH_HOUR";

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{setting}; set it to how many mails each hour, a whole number above nought")]
pub struct UnreadableMailCap {
    pub setting: Setting,
}

impl Settings {
    pub fn mail_caps(&self) -> Result<MailCaps, UnreadableMailCap> {
        let unless_set = MailCaps::default();

        Ok(MailCaps {
            anyone_each_hour: each_hour(
                self.mail_anyone_each_hour.as_ref(),
                unless_set.anyone_each_hour,
            )?,
            invitations_each_hour: each_hour(
                self.mail_invitations_each_hour.as_ref(),
                unless_set.invitations_each_hour,
            )?,
            guest_links_each_hour: each_hour(
                self.mail_guest_links_each_hour.as_ref(),
                unless_set.guest_links_each_hour,
            )?,
        })
    }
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
