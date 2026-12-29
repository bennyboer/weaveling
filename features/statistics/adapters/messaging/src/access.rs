use statistics_core::StatisticsCore;

access::roles_listener!(
    RememberRolesListener,
    StatisticsCore,
    "statistics-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    StatisticsCore,
    "statistics-remember-standing"
);
