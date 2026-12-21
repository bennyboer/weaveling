use ideas_core::IdeasCore;

members_contract::access_roles_listener!(RememberRolesListener, IdeasCore, "ideas-remember-roles");

projects_contract::access_standing_listener!(
    RememberStandingListener,
    IdeasCore,
    "ideas-remember-standing"
);
