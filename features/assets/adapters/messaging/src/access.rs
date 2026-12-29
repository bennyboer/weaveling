use assets_core::AssetsCore;

access::roles_listener!(RememberRolesListener, AssetsCore, "assets-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    AssetsCore,
    "assets-remember-standing"
);

access::operators_listener!(
    RememberOperatorsListener,
    AssetsCore,
    "assets-remember-operators"
);
