use appearances_core::AppearancesCore;

access::roles_listener!(
    RememberRolesListener,
    AppearancesCore,
    "appearances-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    AppearancesCore,
    "appearances-remember-standing"
);
