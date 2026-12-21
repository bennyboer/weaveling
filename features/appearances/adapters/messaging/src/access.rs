use appearances_core::AppearancesCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    AppearancesCore,
    "appearances-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    AppearancesCore,
    "appearances-remember-standing"
);
