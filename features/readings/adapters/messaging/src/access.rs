use readings_core::ReadingsCore;

access::roles_listener!(
    RememberRolesListener,
    ReadingsCore,
    "readings-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    ReadingsCore,
    "readings-remember-standing"
);
