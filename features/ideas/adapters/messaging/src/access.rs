use ideas_core::IdeasCore;

access::roles_listener!(RememberRolesListener, IdeasCore, "ideas-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    IdeasCore,
    "ideas-remember-standing"
);
