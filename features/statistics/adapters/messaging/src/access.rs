use statistics_core::StatisticsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    StatisticsCore,
    "statistics-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    StatisticsCore,
    "statistics-remember-standing"
);
