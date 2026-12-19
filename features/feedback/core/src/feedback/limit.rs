use crate::error::FeedbackError;

/// The most subjects counted at once, so one question stays small however many subjects there are.
pub const COUNTED_AT_ONCE: usize = 100;

/// Refuses where more than `COUNTED_AT_ONCE` subjects, places or pieces are asked for at once.
pub(crate) fn assert_within(asked: usize) -> Result<(), FeedbackError> {
    if asked > COUNTED_AT_ONCE {
        return Err(FeedbackError::TooManyCounted);
    }

    Ok(())
}
