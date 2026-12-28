use super::Setting;

/// A stretch of time tries are counted over: a whole number of s, min, h or d,
/// from a second to a day, as tries are forgotten after a day.
pub(crate) fn of(setting: &Setting) -> Option<time::Duration> {
    units::duration(&setting.value)
        .ok()
        .and_then(|per| time::Duration::try_from(per).ok())
        .filter(|per| *per >= time::Duration::SECOND && *per <= throttling::Tries::FORGOTTEN_AFTER)
}
