use projects_core::ProjectsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    ProjectsCore,
    "projects-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    ProjectsCore,
    "projects-remember-standing"
);
