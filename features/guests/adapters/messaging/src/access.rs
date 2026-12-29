use guests_core::GuestsCore;

access::roles_listener!(RememberRolesListener, GuestsCore, "guests-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    GuestsCore,
    "guests-remember-standing"
);
