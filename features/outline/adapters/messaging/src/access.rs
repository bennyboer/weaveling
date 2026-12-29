use outline_core::OutlinesCore;

access::roles_listener!(
    RememberRolesListener,
    OutlinesCore,
    "outline-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    OutlinesCore,
    "outline-remember-standing"
);
