use projects_core::ProjectsCore;

access::roles_listener!(
    RememberRolesListener,
    ProjectsCore,
    "projects-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    ProjectsCore,
    "projects-remember-standing"
);
