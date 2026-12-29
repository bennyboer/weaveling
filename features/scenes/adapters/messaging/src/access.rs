use scenes_core::ScenesCore;

access::roles_listener!(RememberRolesListener, ScenesCore, "scenes-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    ScenesCore,
    "scenes-remember-standing"
);
