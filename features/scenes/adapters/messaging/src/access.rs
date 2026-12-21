use scenes_core::ScenesCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    ScenesCore,
    "scenes-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    ScenesCore,
    "scenes-remember-standing"
);
