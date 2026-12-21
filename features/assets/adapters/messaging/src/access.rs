use assets_core::AssetsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    AssetsCore,
    "assets-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    AssetsCore,
    "assets-remember-standing"
);

accounts_contract::access_operators_listener!(
    RememberOperatorsListener,
    AssetsCore,
    "assets-remember-operators"
);
