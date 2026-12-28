use throttling::Allowance;

/// How much one account may hold, and how often it may do what fills the instance.
/// Past an allowance, the account waits for its next stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EachAccount {
    /// The projects it may hold.
    pub projects: usize,
    pub starting_projects: Allowance,
    pub making_reading_copies: Allowance,
    /// Assets uploaded or copied.
    pub uploading: Allowance,
    /// Drafts and replies begun, by an account or a guest alike.
    pub giving_feedback: Allowance,
    /// People invited, into a project or as guests.
    pub inviting: Allowance,
}

impl Default for EachAccount {
    fn default() -> Self {
        Self {
            projects: projects_core::PROJECTS_PER_ACCOUNT.most(),
            starting_projects: projects_core::STARTING_PROJECTS_ALLOWED,
            making_reading_copies: readings_core::MAKING_READING_COPIES_ALLOWED,
            uploading: assets_core::UPLOADING_ALLOWED,
            giving_feedback: feedback_core::GIVING_FEEDBACK_ALLOWED,
            inviting: invitations_core::INVITING_ALLOWED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unless_told_an_account_holds_two_hundred_projects_and_is_allowed_as_much_each_hour_as_the_features_say()
     {
        // expect: the allowances unless told otherwise
        assert_eq!(
            EachAccount::default(),
            EachAccount {
                projects: 200,
                starting_projects: Allowance::hourly(5),
                making_reading_copies: Allowance::hourly(30),
                uploading: Allowance::hourly(100),
                giving_feedback: Allowance::hourly(300),
                inviting: Allowance::hourly(20),
            }
        );
    }
}
