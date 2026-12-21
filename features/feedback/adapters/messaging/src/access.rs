use feedback_core::FeedbackCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    FeedbackCore,
    "feedback-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    FeedbackCore,
    "feedback-remember-standing"
);
