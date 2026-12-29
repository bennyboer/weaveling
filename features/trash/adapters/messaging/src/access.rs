use trash_core::TrashCore;

access::roles_listener!(RememberRolesListener, TrashCore, "trash-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    TrashCore,
    "trash-remember-standing"
);
