use comments_core::CommentsCore;

access::roles_listener!(
    RememberRolesListener,
    CommentsCore,
    "comments-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    CommentsCore,
    "comments-remember-standing"
);
