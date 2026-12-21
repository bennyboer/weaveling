use outline_core::OutlinesCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    OutlinesCore,
    "outline-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    OutlinesCore,
    "outline-remember-standing"
);
