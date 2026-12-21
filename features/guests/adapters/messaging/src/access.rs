use guests_core::GuestsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    GuestsCore,
    "guests-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    GuestsCore,
    "guests-remember-standing"
);
