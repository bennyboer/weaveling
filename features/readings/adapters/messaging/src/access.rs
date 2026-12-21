use readings_core::ReadingsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    ReadingsCore,
    "readings-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    ReadingsCore,
    "readings-remember-standing"
);
