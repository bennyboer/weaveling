use feedback_core::FeedbackCore;

access::roles_listener!(
    RememberRolesListener,
    FeedbackCore,
    "feedback-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    FeedbackCore,
    "feedback-remember-standing"
);
