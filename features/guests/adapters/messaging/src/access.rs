use guests_core::GuestsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    GuestsCore,
    "guests-remember-roles",
    "A change to a project's members did not reach the guests feature. The wrong people may see or change the links to the project's reading copies."
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    GuestsCore,
    "guests-remember-standing",
    "The guests feature did not learn that a project was started, put in the trash, restored or deleted. Its reading copies may be shared by links while it is in the trash, or not after it was restored."
);
