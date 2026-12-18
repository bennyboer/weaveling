ids::id!(NoticeId, "notice_");

/// Where the ids of notices made from what they tell are drawn from, so the same telling makes the same id.
const TOLD_ONCE: uuid::Uuid = uuid::Uuid::from_u128(0x5e1f_70e5_9a1d_4b6c_8f3e_2d7a_c0de_f00d);

impl NoticeId {
    /// The id of the one notice an account is told of a submission by, however often the submission is heard.
    pub fn of_submission(submission: &str, account: &str) -> Self {
        Self::from(uuid::Uuid::new_v5(
            &TOLD_ONCE,
            format!("{submission}/{account}").as_bytes(),
        ))
    }
}
